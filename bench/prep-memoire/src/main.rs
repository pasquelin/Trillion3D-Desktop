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
//! - it builds the loads (`kernels/`) once per global allocator, each in a target folder of its
//!   own over one shared build folder, at the level `apple-m2`, the release profile restated by
//!   `--config`, and checks that each build runs the allocator, the level, the options and the
//!   pressure reading asked for;
//! - it runs each build several times: in each pass, every launch of every build once, in an
//!   order drawn from the seed, a pause before each, the conditions of the machine read after
//!   each; a launch that fails is written down and the others go on; the readings of A5, A6 and
//!   of the monotony of D1 are made in processes of their own, fresh;
//! - it merges the samples of every launch of a build, computes their statistics, and the
//!   comparisons the demand's questions read.

use bench_runner::{
    Bench, Context, Stop, command_line, hide_personal, output_of, setting_text, text_in,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

/// One build of the loads: one global allocator.
struct Variant {
    name: &'static str,
    /// The feature of `kernels/Cargo.toml` that chooses its allocator; empty for the system's.
    feature: &'static str,
    /// The parts it runs, A5 and A6 in processes of their own.
    parts: &'static [&'static str],
    /// A build whose allocator counts (part E): its A1 runs only at the counting threads.
    counting: bool,
    /// Whether it runs A1 at the counting threads, in a launch of its own the same in every
    /// build that Q-E compares (the counters, and the allocators they wrap).
    counting_a1: bool,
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
        counting_a1: true,
        mimalloc_major: None,
    },
    Variant {
        name: "mimalloc3",
        feature: "mimalloc3",
        parts: &[
            "A1", "A2", "A3", "A4", "A5", "A6", "B", "C", "D1", "D2", "F", "G",
        ],
        counting: false,
        counting_a1: true,
        mimalloc_major: Some(3),
    },
    Variant {
        name: "mimalloc2",
        feature: "mimalloc2",
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: false,
        mimalloc_major: Some(2),
    },
    Variant {
        name: "snmalloc",
        feature: "snmalloc",
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: false,
        mimalloc_major: None,
    },
    Variant {
        name: "jemalloc",
        feature: "jemalloc",
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: false,
        mimalloc_major: None,
    },
    Variant {
        name: "count-cap",
        feature: "count-cap",
        parts: COUNTING_PARTS,
        counting: true,
        counting_a1: true,
        mimalloc_major: Some(3),
    },
    Variant {
        name: "count-stats-alloc",
        feature: "count-stats-alloc",
        parts: COUNTING_PARTS,
        counting: true,
        counting_a1: true,
        mimalloc_major: None,
    },
    Variant {
        name: "count-allocation-counter",
        feature: "count-allocation-counter",
        parts: COUNTING_PARTS,
        counting: true,
        counting_a1: true,
        mimalloc_major: None,
    },
];

/// Every part, in the order of the demand.
const ALL_PARTS: [&str; 13] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "B", "C", "D1", "D2", "E", "F", "G",
];

/// The modes of A5: the process sleeps between its readings, or keeps allocating a little.
const A5_MODES: [&str; 2] = ["idle", "active"];

/// The parts of A that a launch of the allocators runs together, the same in every build.
const ALLOCATOR_LOADS: [&str; 4] = ["A1", "A2", "A3", "A4"];
/// The parts run together in a launch of their own, besides A, in the builds that have them.
const OTHER_PARTS: [&str; 7] = ["B", "C", "D1", "D2", "E", "F", "G"];

/// The folder of the loads, relative to the root, and the build folders relative to it: one
/// target folder per build (`<BUILD_FOLDER>/<build>`, which holds its program), over one build
/// folder of intermediate files shared by every build (`<BUILD_FOLDER>/<SHARED_BUILD>`, where
/// Cargo keeps the artifacts of different features apart and builds what they share once).
const KERNELS: &str = "bench/prep-memoire/kernels";
const KERNELS_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-memoire-kernels";
const SHARED_BUILD: &str = "shared";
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
const ALLOCATOR_CHANGING_VARIABLES: [&str; 29] = [
    "CPPFLAGS",
    "LDFLAGS",
    "ARFLAGS",
    "RANLIB",
    "CPATH",
    "C_INCLUDE_PATH",
    "CPLUS_INCLUDE_PATH",
    "LIBRARY_PATH",
    "CMAKE",
    "EXTRA_CFLAGS",
    "EXTRA_LDFLAGS",
    "TARGET_CC",
    "TARGET_CXX",
    "TARGET_CFLAGS",
    "TARGET_CXXFLAGS",
    "TARGET_AR",
    "TARGET_ARFLAGS",
    "TARGET_RANLIB",
    "TARGET_CXXSTDLIB",
    "CRATE_CC_NO_DEFAULTS",
    // Read by `bindgen` (through `clang-sys`) for the bindings of `libproc`.
    "LIBCLANG_PATH",
    "LIBCLANG_STATIC_PATH",
    "CLANG_PATH",
    "LLVM_CONFIG_PATH",
    "LD_LIBRARY_PATH",
    "MALLOC_CONF",
    "_RJEM_MALLOC_CONF",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
];
const ALLOCATOR_CHANGING_PREFIXES: [&str; 16] = [
    "AARCH64_APPLE_DARWIN_",
    "CC_",
    "CXX_",
    "CFLAGS_",
    "CXXFLAGS_",
    "AR_",
    "ARFLAGS_",
    "RANLIB_",
    // `CXXSTDLIB` and `CXXSTDLIB_<target>`, read by `cc` for snmalloc, which is C++.
    "CXXSTDLIB",
    // `BINDGEN_EXTRA_CLANG_ARGS` and its forms by target.
    "BINDGEN_",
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
    /// A list read sorted, each value once.
    List(&'static [u64]),
    /// A list read in the order given, as given.
    Ordered(&'static [u64]),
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

const fn ordered_list(
    variable: &'static str,
    key: &'static str,
    default: &'static [u64],
    least: u64,
) -> Setting {
    Setting {
        variable,
        key,
        default: SettingDefault::Ordered(default),
        least,
    }
}

/// The least number of samples of a measure (the demand: median and interquartile range of at
/// least ten samples), and of a trial. It holds too for the fresh processes of A5 and of the
/// monotony of D1, each of which gives one sample.
const LEAST_SAMPLES: u64 = 10;
const LEAST_TRIAL_SAMPLES: u64 = 1;
/// The object sizes the loads build (`with_words!` in `kernels/src/main.rs`).
const OBJECT_SIZES: [u64; 6] = [16, 32, 64, 128, 256, 512];

/// Every setting of the bench but the lists of names (`T3DD_PREP_MEMOIRE_VARIANTS`,
/// `T3DD_PREP_MEMOIRE_PARTS`, `T3DD_PREP_MEMOIRE_A5_MODES`). The whole numbers marked « over
/// all runs » are split between the launches of a build; the others hold in each launch.
const SETTINGS: [Setting; 55] = [
    whole("T3DD_PREP_MEMOIRE_RUNS", "runs", 3, 1),
    whole(
        "T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS",
        "launch_pause_ms",
        2000,
        0,
    ),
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
    ordered_list(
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
        &[0, 10, 100, 1000, 1500, 5000],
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
    whole(
        "T3DD_PREP_MEMOIRE_B_FRAMES_PER_RESET_SAMPLE",
        "b_frames_per_reset_sample",
        20,
        1,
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
    // Over all runs: fresh processes of the monotony; the calls are split between them.
    whole(
        "T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES",
        "d1_monotony_processes",
        10,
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
    whole(
        "T3DD_PREP_MEMOIRE_G_PACKET_WRITES",
        "g_packet_writes",
        64,
        1,
    ),
    whole("T3DD_PREP_MEMOIRE_G_SINGLE_EVERY", "g_single_every", 16, 2),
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
    /// Whether `variant` runs `part` and the settings ask for it.
    fn runs(&self, variant: &Variant, part: &str) -> bool {
        variant.parts.contains(&part) && self.has(part)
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
        (SettingDefault::List(d) | SettingDefault::Ordered(d), None) => json!(d),
        (SettingDefault::List(_), Some(text)) => {
            let mut items: Vec<u64> = text.split(',').map(number).collect::<Result<_, _>>()?;
            items.sort_unstable();
            items.dedup();
            json!(items)
        }
        (SettingDefault::Ordered(_), Some(text)) => {
            json!(
                text.split(',')
                    .map(number)
                    .collect::<Result<Vec<u64>, _>>()?
            )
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
    if whole_in(&values, "b_small_slice_min") > whole_in(&values, "b_small_slice_max") {
        return Err(Stop::Usage(
            "T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MIN is above T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MAX"
                .into(),
        ));
    }
    let variant_names: Vec<&'static str> = VARIANTS.iter().map(|v| v.name).collect();
    let chosen = read_names(lookup, "T3DD_PREP_MEMOIRE_VARIANTS", &variant_names)?;
    let p = Params {
        values,
        variants: VARIANTS
            .iter()
            .filter(|v| chosen.contains(&v.name))
            .collect(),
        parts: read_names(lookup, "T3DD_PREP_MEMOIRE_PARTS", &ALL_PARTS)?,
        a5_modes: read_names(lookup, "T3DD_PREP_MEMOIRE_A5_MODES", &A5_MODES)?,
    };
    if plan_launches(&p, 0).is_empty() {
        return Err(Stop::Usage(
            "no build of T3DD_PREP_MEMOIRE_VARIANTS runs a part of T3DD_PREP_MEMOIRE_PARTS: \
             nothing would be measured"
                .into(),
        ));
    }
    check_floors(&p, trial)?;
    Ok(p)
}

/// The parts that take a share of the samples per case ([`check_floors`]).
const SAMPLED_PARTS: &[&str] = &["A1", "A2", "C", "D1", "D2", "F", "G"];

/// The least values of the totals split between launches, rounds, processes and threads, each
/// checked only when a part it concerns runs (a build chosen runs a part chosen).
fn check_floors(p: &Params, trial: bool) -> Result<(), Stop> {
    let runs_any = |parts: &[&str]| {
        p.variants
            .iter()
            .any(|v| parts.iter().any(|part| p.runs(v, part)))
    };
    // B's frames: `B_FRAMES` in the builds that do not count, `B_COUNT_FRAMES` in those that do.
    let runs_b = |counting: bool| {
        p.variants
            .iter()
            .any(|v| v.counting == counting && p.runs(v, "B"))
    };
    let least_samples = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    // Each of them gives one sample per case, or per process.
    for (variable, key, parts) in [
        ("T3DD_PREP_MEMOIRE_SAMPLES", "samples_total", SAMPLED_PARTS),
        (
            "T3DD_PREP_MEMOIRE_A5_PROCESSES",
            "a5_processes",
            &["A5", "A6"][..],
        ),
        (
            "T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES",
            "d1_monotony_processes",
            &["D1"][..],
        ),
    ] {
        if runs_any(parts) && p.whole(key) < least_samples {
            return Err(Stop::Usage(format!(
                "{variable} must be at least {least_samples}{}",
                if trial { "" } else { " for a measure" }
            )));
        }
    }
    // A total split between the launches, then between the rounds of a launch, leaves at least
    // one to each; the processes, at least one to each launch.
    let runs = p.whole("runs");
    let runs_rounds = runs * p.whole("rounds");
    for (variable, key, least, concerned) in [
        (
            "T3DD_PREP_MEMOIRE_SAMPLES",
            "samples_total",
            runs_rounds,
            runs_any(SAMPLED_PARTS),
        ),
        (
            "T3DD_PREP_MEMOIRE_A3_CYCLES",
            "a3_cycles",
            runs_rounds,
            runs_any(&["A3", "A4"]),
        ),
        (
            "T3DD_PREP_MEMOIRE_B_FRAMES",
            "b_frames",
            runs_rounds,
            runs_b(false),
        ),
        (
            "T3DD_PREP_MEMOIRE_B_COUNT_FRAMES",
            "b_count_frames",
            runs_rounds,
            runs_b(true),
        ),
        (
            "T3DD_PREP_MEMOIRE_A5_PROCESSES",
            "a5_processes",
            runs,
            runs_any(&["A5", "A6"]),
        ),
        (
            "T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES",
            "d1_monotony_processes",
            runs,
            runs_any(&["D1"]),
        ),
        (
            "T3DD_PREP_MEMOIRE_D1_MONOTONY_CALLS",
            "d1_monotony_calls",
            p.whole("d1_monotony_processes") * p.whole("d1_monotony_threads"),
            runs_any(&["D1"]),
        ),
    ] {
        if concerned && p.whole(key) < least {
            return Err(Stop::Usage(format!(
                "{variable} must be at least {least} (RUNS × ROUNDS, RUNS, or PROCESSES × \
                 THREADS): each launch, round, process and thread takes a share"
            )));
        }
    }
    Ok(())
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
        format!("build.build-dir=\"{KERNELS_TO_ROOT}/{BUILD_FOLDER}/{SHARED_BUILD}\""),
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

/// The sizes the loads allocate (A1, A2, A3, A4, A5), from the settings: `--describe` allocates
/// one block of each before it reads the malloc zones of the process.
fn described_sizes(p: &Params) -> String {
    let mut sizes: Vec<u64> = ["a1_sizes", "a3_alternate", "a3_targets"]
        .iter()
        .filter_map(|key| p.values.get(*key).and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_u64)
        .chain([p.whole("a5_block_bytes")])
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    sizes
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The part `index` of `total` split over `parts`: the first parts take one more when it does
/// not divide.
fn split(total: u64, parts: u64, index: u64) -> u64 {
    let parts = parts.max(1);
    total / parts + u64::from(index < total % parts)
}

/// SplitMix64, for the order of the launches: the same order for a seed on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Shuffles `items` (Fisher and Yates); the small bias of the modulo does not matter for an
    /// order.
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for k in (1..items.len()).rev() {
            let j = (self.next() % (k as u64 + 1)) as usize;
            items.swap(k, j);
        }
    }
}

/// The sets of the loads of A (`a_set` in a launch's parameters, `set` in a case's): the launch
/// every allocator runs alike, and A1 at the counting threads, run alike by the counters and the
/// allocators they wrap.
const SET_ALLOCATORS: &str = "allocators";
const SET_COUNTING: &str = "counting";

/// One launch of the loads: a build, its parts, and what sets it apart from the other launches.
struct Launch {
    variant: &'static Variant,
    label: String,
    parts: Vec<&'static str>,
    /// The mode of A5, for a launch of A5.
    mode: &'static str,
    /// The set of the loads of A: [`SET_ALLOCATORS`] or [`SET_COUNTING`].
    set: &'static str,
    /// A fresh process (A5, A6, monotony of D1): no pause before it after another fresh one.
    fresh: bool,
    /// For the monotony of D1: the index of the process over all runs, for its share of the
    /// calls.
    monotony_process: u64,
}

/// The launches of pass `run`, in the order drawn for it from the seed.
fn plan_launches(p: &Params, run: u64) -> Vec<Launch> {
    let runs = p.whole("runs");
    let picked = |variant: &Variant, among: &[&'static str]| -> Vec<&'static str> {
        among
            .iter()
            .copied()
            .filter(|x| p.runs(variant, x))
            .collect()
    };
    let mut out = Vec::new();
    for &variant in &p.variants {
        let launch = |label: String, parts: Vec<&'static str>, set, fresh| Launch {
            variant,
            label: format!("{}-run{run}-{label}", variant.name),
            parts,
            mode: A5_MODES[0],
            set,
            fresh,
            monotony_process: 0,
        };
        if !variant.counting {
            let parts = picked(variant, &ALLOCATOR_LOADS);
            if !parts.is_empty() {
                out.push(launch("allocators".into(), parts, SET_ALLOCATORS, false));
            }
        }
        if variant.counting_a1 && p.runs(variant, "A1") {
            out.push(launch(
                "counting-a1".into(),
                vec!["A1"],
                SET_COUNTING,
                false,
            ));
        }
        let others = picked(variant, &OTHER_PARTS);
        if !others.is_empty() {
            out.push(launch("parts".into(), others, SET_ALLOCATORS, false));
        }
        if p.runs(variant, "D1") {
            let total = p.whole("d1_monotony_processes");
            let first: u64 = (0..run).map(|r| split(total, runs, r)).sum();
            for i in 0..split(total, runs, run) {
                let mut l = launch(
                    format!("d1-monotony-{i}"),
                    vec!["D1-monotony"],
                    SET_ALLOCATORS,
                    true,
                );
                l.monotony_process = first + i;
                out.push(l);
            }
        }
        if variant.parts.contains(&"A5") && (p.has("A5") || p.has("A6")) {
            for i in 0..split(p.whole("a5_processes"), runs, run) {
                if p.has("A5") {
                    for &mode in &p.a5_modes {
                        let mut l =
                            launch(format!("a5-{mode}-{i}"), vec!["A5"], SET_ALLOCATORS, true);
                        l.mode = mode;
                        out.push(l);
                    }
                } else {
                    out.push(launch(format!("a6-{i}"), vec!["A6"], SET_ALLOCATORS, true));
                }
            }
        }
    }
    Rng(p.whole("seed") ^ run.wrapping_mul(0x2545_F491_4F6C_DD1D)).shuffle(&mut out);
    out
}

/// The parameters of `launch` in run `run`: the settings, the parts, and the share of this
/// launch of what is counted over all runs.
fn launch_params(p: &Params, launch: &Launch, run: u64) -> Value {
    let runs = p.whole("runs");
    let mut values = p.values.clone();
    let share = |key: &str| split(p.whole(key), runs, run);
    values.insert("allocator".into(), json!(launch.variant.name));
    values.insert("parts".into(), json!(launch.parts));
    values.insert("samples".into(), json!(share("samples_total")));
    for key in ["a3_cycles", "b_frames", "b_count_frames"] {
        values.insert(key.into(), json!(share(key)));
    }
    values.insert(
        "d1_monotony_calls".into(),
        json!(split(
            p.whole("d1_monotony_calls"),
            p.whole("d1_monotony_processes"),
            launch.monotony_process
        )),
    );
    let threads = if launch.set == SET_COUNTING {
        "counting_threads"
    } else {
        "a_threads"
    };
    values.insert("a_threads".into(), values[threads].clone());
    values.insert("a_set".into(), json!(launch.set));
    values.insert("a5_mode".into(), json!(launch.mode));
    // The loads write Q-A4's share per process, null below it.
    values.insert("q_a4_moot_share".into(), json!(Q_A4_MOOT_SHARE));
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
            // snmalloc is C++.
            "c++": text_in(&kernels, "c++", &["--version"]).unwrap_or_else(|e| e),
            "cmake": text_in(&kernels, "cmake", &["--version"]).unwrap_or_else(|e| e),
        });

        let p = self.params()?;
        let variants = p.variants.clone();
        let sizes = described_sizes(p);
        let sysctl = p
            .values
            .get("d2_sysctl_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let reads_pressure = p.has("D2");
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
                Command::new(program(root, variant)).args([
                    "--describe",
                    "--sizes",
                    &sizes,
                    "--sysctl",
                    &sysctl,
                ]),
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
            // A pressure reading that fails would stop D2 after the other parts: refused here.
            if reads_pressure
                && variant.parts.contains(&"D2")
                && compiled["pressure_reading"]["value"].is_null()
            {
                return Err(Stop::Usage(format!(
                    "T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME: the build {} cannot read it: {}",
                    variant.name, compiled["pressure_reading"]
                )));
            }
            self.described.insert(variant.name.to_owned(), compiled);
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let runs = p.whole("runs");
        let pause = Duration::from_millis(p.whole("launch_pause_ms"));
        let mut outputs: Vec<(&'static Variant, String, PathBuf)> = Vec::new();
        let mut runs_log = Vec::new();
        let mut failed = Vec::new();
        // A fresh process needs no pause after another fresh one; after a launch of the loads
        // (A3 at 64 MiB on 12 threads, say), it waits as any launch does.
        let mut after_fresh = true;
        for run in 0..runs {
            for launch in plan_launches(p, run) {
                let label = &launch.label;
                let params_path = context.raw.join(format!("{label}.params.json"));
                let output = context.raw.join(format!("{label}.json"));
                std::fs::write(&params_path, launch_params(p, &launch, run).to_string())
                    .map_err(|e| Stop::Failed(format!("{}: {e}", params_path.display())))?;
                if !(launch.fresh && after_fresh) {
                    std::thread::sleep(pause);
                }
                after_fresh = launch.fresh;
                eprintln!("prep-memoire: launch {label}");
                let status = Command::new(program(&context.root, launch.variant))
                    .arg("--params")
                    .arg(&params_path)
                    .arg("--output")
                    .arg(&output)
                    .status();
                let entry = json!({
                    "launch": label,
                    "variant": launch.variant.name,
                    "run": run,
                    "parts": launch.parts,
                    "conditions_after": context.machine.conditions(),
                });
                let why = match status {
                    Ok(status) if status.success() => {
                        runs_log.push(entry);
                        outputs.push((launch.variant, label.clone(), output));
                        continue;
                    }
                    Ok(status) => status.to_string(),
                    Err(e) => e.to_string(),
                };
                // Written down; the other launches go on, and the result says what is missing.
                eprintln!("prep-memoire: the launch {label} failed ({why}); going on");
                failed.push(json!({ "launch": entry, "why": why, "params": params_path }));
            }
        }
        let mut merged: BTreeMap<(String, String), Merged> = BTreeMap::new();
        for (variant, label, output) in &outputs {
            let read = std::fs::read_to_string(output)
                .map_err(|e| e.to_string())
                .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()));
            let result = match read {
                Ok(result) => result,
                Err(why) => {
                    failed.push(json!({ "launch": label, "why": format!("its output: {why}") }));
                    continue;
                }
            };
            for case in result["cases"].as_array().into_iter().flatten() {
                let id = case["id"].as_str().unwrap_or("").to_owned();
                merged
                    .entry((variant.name.to_owned(), id))
                    .or_insert_with(|| Merged::new(variant.name, case))
                    .add(case)
                    .map_err(Stop::Failed)?;
            }
        }
        if merged.is_empty() {
            return Err(Stop::Failed(format!(
                "no launch gave a result; failed: {}",
                json!(failed)
            )));
        }
        for case in merged.values_mut() {
            case.finish();
        }
        let cases: Vec<&Merged> = merged.values().collect();
        let (comparisons, unanswered) = compare(&cases);
        let readings = readings(&cases);
        let reusable = reusable_rule(&cases, p);
        let summaries: Vec<Value> = cases.iter().map(|c| c.summary()).collect();
        let result = json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": p.variants.iter().map(|v| json!({
                "variant": v.name,
                "feature": v.feature,
                "parts": v.parts,
                "build": replay_build(v),
                "described": self.described.get(v.name),
            })).collect::<Vec<_>>(),
            "noise_rule": "a gap between two medians is read only past twice the larger interquartile range of the two; otherwise: in the noise. No ratio is written for a median at or below the resolution of its metric (the step of the clock over the operations one timing holds)",
            "raw_samples": "every sample of every launch is in the raw folder of the run (bench/resultats/brut/prep-memoire/<date>/), one JSON per launch; this result holds their statistics",
            "launches": runs_log,
            "failed_launches": failed,
            "comparisons": comparisons,
            "unanswered_comparisons": unanswered,
            "readings": readings,
            "q_a4": reusable,
            "cases": summaries,
        });
        if context.trial || failed.is_empty() {
            return Ok(result);
        }
        // A measure with a launch missing is not a result: what merged is kept beside the raw
        // outputs, and the run fails (its result then says only why).
        let partial = context.raw.join(PARTIAL_RESULT);
        std::fs::write(&partial, hide_personal(&result.to_string()) + "\n")
            .map_err(|e| Stop::Failed(format!("{}: {e}", partial.display())))?;
        let labels: Vec<String> = failed
            .iter()
            .map(|f| {
                let launch = &f["launch"];
                let label = launch["launch"].as_str().or(launch.as_str()).unwrap_or("?");
                format!("{label} ({})", f["why"].as_str().unwrap_or("?"))
            })
            .collect();
        Err(Stop::Failed(format!(
            "{} launch(es) failed: {}; the result merged from the others: {}",
            labels.len(),
            labels.join(", "),
            partial.display()
        )))
    }
}

/// The result merged from the launches that ran, written in the raw folder when a measure has
/// a launch missing.
const PARTIAL_RESULT: &str = "partial-result.json";

/// A case of one build, its samples merged over every launch.
struct Merged {
    variant: &'static str,
    id: String,
    part: String,
    candidate: String,
    params: Value,
    units: BTreeMap<String, String>,
    /// The resolution of each metric that has one, in its unit (the largest of the launches).
    resolutions: BTreeMap<String, f64>,
    samples: BTreeMap<String, Vec<f64>>,
    /// By lowest ns of a bucket: the first ns above it, and the count.
    histograms: BTreeMap<String, BTreeMap<u64, (u64, u64)>>,
    info: Vec<Value>,
    /// The statistics of each metric, computed once by [`Merged::finish`].
    stats: BTreeMap<String, Stats>,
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
            resolutions: BTreeMap::new(),
            samples: BTreeMap::new(),
            histograms: BTreeMap::new(),
            info: Vec::new(),
            stats: BTreeMap::new(),
        }
    }

    /// Adds the metrics of one launch. A metric with no sample at all is refused: the shares
    /// of the settings leave every launch and round at least one.
    fn add(&mut self, case: &Value) -> Result<(), String> {
        let metrics = case["metrics"]
            .as_object()
            .ok_or_else(|| format!("{}: a launch has no metrics", self.id))?;
        for (name, metric) in metrics {
            self.units.insert(
                name.clone(),
                metric["unit"].as_str().unwrap_or("").to_owned(),
            );
            if let Some(r) = metric["resolution"].as_f64() {
                let kept = self.resolutions.entry(name.clone()).or_insert(r);
                *kept = kept.max(r);
            }
            if let Some(list) = metric["samples"].as_array() {
                if list.is_empty() {
                    return Err(format!("{}: {name} has no sample in a launch", self.id));
                }
                // A reading that failed is written `null`: kept apart, never a zero.
                self.samples
                    .entry(name.clone())
                    .or_default()
                    .extend(list.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)));
            } else if let Some(buckets) = metric["histogram"].as_array() {
                let h = self.histograms.entry(name.clone()).or_default();
                for b in buckets {
                    let (Some(lower), Some(upper), Some(count)) =
                        (b[0].as_u64(), b[1].as_u64(), b[2].as_u64())
                    else {
                        return Err(format!(
                            "{}: a bucket of {name} is not three numbers",
                            self.id
                        ));
                    };
                    h.entry(lower).or_insert((upper, 0)).1 += count;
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

    /// Computes the statistics of every metric, once all launches are added.
    fn finish(&mut self) {
        let from_samples = self
            .samples
            .iter()
            .filter_map(|(name, values)| Some((name.clone(), Stats::of_samples(values)?)));
        let from_histograms = self
            .histograms
            .iter()
            .map(|(name, h)| (name.clone(), Stats::of_histogram(h)));
        self.stats = from_samples.chain(from_histograms).collect();
    }

    fn summary(&self) -> Value {
        let mut metrics = Map::new();
        for (name, stats) in &self.stats {
            let mut m = stats.to_json();
            m["unit"] = json!(self.units.get(name));
            m["resolution"] = json!(self.resolutions.get(name));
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
/// apart. With every reading failed, the count is 0 and the figures are not numbers (`null`).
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
    /// No reading to sum up: the count 0, the figures not numbers, `failed` readings that failed.
    fn nothing(failed: u64) -> Self {
        Self {
            median: f64::NAN,
            q1: f64::NAN,
            q3: f64::NAN,
            p99: f64::NAN,
            min: f64::NAN,
            max: f64::NAN,
            count: 0,
            failed,
        }
    }

    /// `None` for no value at all.
    fn of_samples(values: &[f64]) -> Option<Self> {
        if values.is_empty() {
            return None;
        }
        let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
        let failed = (values.len() - sorted.len()) as u64;
        sorted.sort_by(f64::total_cmp);
        let (Some(&first), Some(&last)) = (sorted.first(), sorted.last()) else {
            return Some(Self::nothing(failed));
        };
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

    /// From a histogram: each quantile is the bucket that holds its rank, read by
    /// [`bucket_value`]. An empty histogram (no write lost, say) is kept, its count 0.
    fn of_histogram(h: &BTreeMap<u64, (u64, u64)>) -> Self {
        let count: u64 = h.values().map(|&(_, n)| n).sum();
        let (Some(first), Some(last)) = (h.first_key_value(), h.last_key_value()) else {
            return Self::nothing(0);
        };
        if count == 0 {
            return Self::nothing(0);
        }
        let at = |q: f64| -> f64 {
            // The rank of the quantile, rounded down; within 0..count.
            let rank = (q * (count - 1) as f64) as u64;
            let mut seen = 0;
            for (&lower, &(upper, n)) in h {
                seen += n;
                if seen > rank {
                    return bucket_value(lower, upper);
                }
            }
            f64::NAN
        };
        Self {
            median: at(0.5),
            q1: at(0.25),
            q3: at(0.75),
            p99: at(0.99),
            min: bucket_value(*first.0, first.1.0),
            max: bucket_value(*last.0, last.1.0),
            count,
            failed: 0,
        }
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

/// The value a bucket of a histogram stands for, from `lower` to `upper` (excluded): an exact
/// bucket (one ns wide) is its own value; a wider one, its middle (as the loads read them,
/// `kernels/src/harness.rs`).
fn bucket_value(lower: u64, upper: u64) -> f64 {
    if upper.saturating_sub(lower) == 1 {
        lower as f64
    } else {
        (lower + upper) as f64 / 2.0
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
    /// The parameters that must have these values.
    only: &'static [(&'static str, Pin)],
}

/// The value a parameter must have.
#[derive(Clone, Copy)]
enum Pin {
    Whole(u64),
    Text(&'static str),
}

impl Pin {
    fn holds(self, value: &Value) -> bool {
        match self {
            Pin::Whole(n) => value.as_u64() == Some(n),
            Pin::Text(t) => value.as_str() == Some(t),
        }
    }

    fn value(self) -> Value {
        match self {
            Pin::Whole(n) => json!(n),
            Pin::Text(t) => json!(t),
        }
    }
}

/// The loads of A in the launch every allocator runs alike.
const ALLOCATORS: (&str, Pin) = ("set", Pin::Text(SET_ALLOCATORS));
/// A1 at the counting threads, in the launch the counters and their allocators run alike.
const COUNTING: (&str, Pin) = ("set", Pin::Text(SET_COUNTING));
/// The thread count the demand reads for Q-A1 and Q-A2.
const AT_8: (&str, Pin) = ("threads", Pin::Whole(8));

const fn pairing(
    question: &'static str,
    part: &'static str,
    a: (&'static str, &'static str),
    b: (&'static str, &'static str),
    metrics: &'static [&'static str],
    only: &'static [(&'static str, Pin)],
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
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A1",
        "A2",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A1",
        "A3",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A1 (information)",
        "A4",
        ("system", "system"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        &[ALLOCATORS, AT_8],
    ),
    // Q-A2: mimalloc 2 against mimalloc 3, at 8 threads.
    pairing(
        "Q-A2",
        "A1",
        ("mimalloc2", "mimalloc2"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A2",
        "A2",
        ("mimalloc2", "mimalloc2"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A2 (information)",
        "A3",
        ("mimalloc2", "mimalloc2"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        &[ALLOCATORS, AT_8],
    ),
    // The references, against mimalloc 3, at every thread count: information.
    pairing(
        "A, references",
        "A1",
        ("snmalloc", "snmalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        "A2",
        ("snmalloc", "snmalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        "A3",
        ("snmalloc", "snmalloc"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        "A1",
        ("jemalloc", "jemalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        "A2",
        ("jemalloc", "jemalloc"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        "A3",
        ("jemalloc", "jemalloc"),
        ("mimalloc3", "mimalloc3"),
        A_CYCLE,
        &[ALLOCATORS],
    ),
    // Q-B1 to Q-B3: every arena and witness against bumpalo.
    pairing(
        "Q-B1",
        "B",
        ("mimalloc3", "bump-scope"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B1, Q-B2",
        "B",
        ("mimalloc3", "bumpalo-herd"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B1, Q-B2",
        "B",
        ("mimalloc3", "bump-scope-pool"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B1, Q-B2",
        "B",
        ("mimalloc3", "blink-alloc"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B3",
        "B",
        ("mimalloc3", "kept-capacity"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B (heap witness)",
        "B",
        ("mimalloc3", "heap-box"),
        ("mimalloc3", "bumpalo"),
        B_TIME,
        &[],
    ),
    // Q-C1: the flat witness against slotmap; Q-C2: the blocks against the flat witness.
    pairing(
        "Q-C1",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "slotmap"),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C1",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "slotmap-dense"),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C (speed reference)",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "slab"),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C (information)",
        "C",
        ("mimalloc3", "witness-flat"),
        ("mimalloc3", "thunderdome"),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C2",
        "C",
        ("mimalloc3", "witness-blocks"),
        ("mimalloc3", "witness-flat"),
        C_OPS,
        &[],
    ),
    // Q-D1: quanta against std.
    pairing(
        "Q-D1",
        "D1",
        ("mimalloc3", "quanta"),
        ("mimalloc3", "std"),
        &["ns_per_call"],
        &[],
    ),
    // Q-E: the cost of each counter, against the allocator it wraps.
    pairing(
        "Q-E1",
        "A1",
        ("count-cap", "count-cap"),
        ("mimalloc3", "mimalloc3"),
        A_TIME,
        &[COUNTING],
    ),
    pairing(
        "Q-E1",
        "A1",
        ("count-stats-alloc", "count-stats-alloc"),
        ("system", "system"),
        A_TIME,
        &[COUNTING],
    ),
    pairing(
        "Q-E2",
        "A1",
        ("count-allocation-counter", "count-allocation-counter"),
        ("system", "system"),
        A_TIME,
        &[COUNTING],
    ),
    // Q-F1: the three tables two by two.
    pairing(
        "Q-F1",
        "F",
        ("mimalloc3", "hashbrown-foldhash"),
        ("mimalloc3", "std-siphash"),
        F_OPS,
        &[],
    ),
    pairing(
        "Q-F1",
        "F",
        ("mimalloc3", "hashbrown-foldhash"),
        ("mimalloc3", "hashbrown-rustc-hash"),
        F_OPS,
        &[],
    ),
    pairing(
        "Q-F1",
        "F",
        ("mimalloc3", "hashbrown-rustc-hash"),
        ("mimalloc3", "std-siphash"),
        F_OPS,
        &[],
    ),
    // Q-G1: the shared queue against one ring per writer.
    pairing(
        "Q-G1",
        "G",
        ("mimalloc3", "crossbeam-shared-queue"),
        ("mimalloc3", "rtrb-ring-per-writer"),
        &["write_ns"],
        &[],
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
        "Q-B2: taking and giving back a member of a shared arena, per frame",
        "B",
        &["member_take_and_give_back_us_per_frame"],
    ),
    (
        "Q-B: memory kept after the reset (live bytes: counting builds)",
        "B",
        &[
            "footprint_kept_after_reset_mib",
            "resident_kept_after_reset_mib",
            "live_bytes_kept_after_reset",
        ],
    ),
    (
        "Q-C1, Q-C2: stale handles answered after reuse, growths, insertions that grew",
        "C",
        &[
            "stale_handles_answered_after_reuse",
            "growths_per_fill",
            "worst_insert_us",
            "worst_growing_insert_us",
            "growing_insert_ns",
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
        "Q-G1: one write timed alone (99th centile; under two steps of the clock is its floor), records lost, reader throughput",
        "G",
        &[
            "accepted_write_ns",
            "lost_write_ns",
            "lost_share",
            "reader_records_per_s",
        ],
    ),
    (
        "Q-G1: cost of two clock readings around a write",
        "G-clock",
        &[],
    ),
    (A_FOOTPRINT_QUESTION, "A3", A_FOOTPRINT),
    (A_FOOTPRINT_QUESTION, "A4", A_FOOTPRINT),
];

/// The footprints of A3 and A4, read the same way in both.
const A_FOOTPRINT_QUESTION: &str = "A3, A4: footprint at full over the reading before the first cycle; kept, over the reading before the round";
const A_FOOTPRINT: &[&str] = &[
    "footprint_growth_at_full_mib",
    "footprint_kept_after_mib",
    "resident_kept_after_mib",
];

/// The readings of [`READINGS`]: for each case, the median, 99th centile, extremes, count and
/// failed readings of each metric (a metric whose readings all failed is kept, its count 0).
/// Their notes are with the case, in `cases`.
fn readings(cases: &[&Merged]) -> Vec<Value> {
    READINGS
        .iter()
        .map(|(question, part, metrics)| {
            let rows: Vec<Value> = cases
                .iter()
                .filter(|c| c.part == *part)
                .filter_map(|c| {
                    let picked: Map<String, Value> = c
                        .stats
                        .iter()
                        .filter(|(name, _)| metrics.is_empty() || metrics.contains(&name.as_str()))
                        .map(|(name, s)| {
                            (
                                name.clone(),
                                json!({
                                    "median": s.median,
                                    "p99": s.p99,
                                    "min": s.min,
                                    "max": s.max,
                                    "count": s.count,
                                    "failed_readings": s.failed,
                                }),
                            )
                        })
                        .collect();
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

/// The comparisons of [`PAIRINGS`], always between cases of the same parameters; and the
/// pairings that gave none (a build or a part not run, or a parameter the question reads, such
/// as 8 threads, not among the settings), so that a question left without an answer says so.
fn compare(cases: &[&Merged]) -> (Vec<Value>, Vec<Value>) {
    let mut out = Vec::new();
    let mut unanswered = Vec::new();
    for pairing in PAIRINGS {
        let find = |(variant, candidate): (&'static str, &'static str)| {
            cases.iter().filter(move |c| {
                c.variant == variant && c.candidate == candidate && c.part == pairing.part
            })
        };
        let before = out.len();
        for a in find(pairing.a) {
            if !pairing
                .only
                .iter()
                .all(|(key, pin)| pin.holds(&a.params[*key]))
            {
                continue;
            }
            for b in find(pairing.b).filter(|b| b.params == a.params) {
                for metric in pairing.metrics {
                    if let (Some(sa), Some(sb)) = (a.stats.get(*metric), b.stats.get(*metric))
                        && sa.count > 0
                        && sb.count > 0
                    {
                        out.push(pair(pairing.question, a, b, metric, sa, sb));
                    }
                }
            }
        }
        if out.len() == before {
            let only: Map<String, Value> = pairing
                .only
                .iter()
                .map(|(key, pin)| ((*key).to_owned(), pin.value()))
                .collect();
            unanswered.push(json!({
                "question": pairing.question,
                "part": pairing.part,
                "a": format!("{}:{}", pairing.a.0, pairing.a.1),
                "b": format!("{}:{}", pairing.b.0, pairing.b.1),
                "only": only,
                "why": "no case of a and b with the same parameters and these values: a build or a part not run, or a value missing from the settings",
            }));
        }
    }
    (out, unanswered)
}

/// Q-A4 as the demand states it (`docs/plan/P1-bancs-preparatoires/core.md`, Q-A4), its
/// thresholds taken as given there: « reusable » stays if the rise of the memory macOS holds
/// reclaimable covers at least this share of G, what left the footprint while staying
/// resident...
const Q_A4_COVER_SHARE: f64 = 0.9;
/// ...and the rule is moot when G is under this share of the memory freed.
const Q_A4_MOOT_SHARE: f64 = 0.1;
/// The build and the mode of A5 the rule reads; the other mode is published for information.
const Q_A4_VARIANT: &str = "mimalloc3";
const Q_A4_MODE: &str = "active";
/// Bytes in a mebibyte, the unit of the readings of memory.
const MIB: f64 = 1_048_576.0;

/// Q-A4 for each case of A5 of [`Q_A4_VARIANT`], at the last instant of the readings after the
/// release (`a5_times_ms`, 5 000 ms by default: the demand's 5 s). Per process: G = F − R, the
/// footprint given back less the resident size given back; the rise of the reclaimable memory
/// between the reading before the allocation and the one at that instant; the share of G it
/// covers. Their statistics, and the rule applied to the medians.
fn reusable_rule(cases: &[&Merged], p: &Params) -> Value {
    let last = p
        .values
        .get("a5_times_ms")
        .and_then(Value::as_array)
        .and_then(|times| times.last())
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let freed_mib = p.whole("a5_bytes") as f64 / MIB;
    let rows: Vec<Value> = cases
        .iter()
        .filter(|c| c.variant == Q_A4_VARIANT && c.part == "A5")
        .map(|c| {
            let series = |name: &str| c.samples.get(name).map_or(&[][..], Vec::as_slice);
            // One value of each per process, in the order of the launches: they line up.
            let footprint = series(&format!("returned_mib_footprint_at_{last}ms"));
            let resident = series(&format!("returned_mib_resident_at_{last}ms"));
            let before = series("reclaimable_before_allocation_mib");
            let after = series(&format!("reclaimable_at_{last}ms_mib"));
            // Per process, as the loads wrote it: null when G is under the moot share.
            let covered = series(&format!(
                "reclaimable_gain_share_of_kept_resident_at_{last}ms"
            ));
            let g: Vec<f64> = footprint.iter().zip(resident).map(|(f, r)| f - r).collect();
            let rise: Vec<f64> = after.iter().zip(before).map(|(a, b)| a - b).collect();
            let stats =
                |values: &[f64]| Stats::of_samples(values).unwrap_or_else(|| Stats::nothing(0));
            let (sg, srise, scovered) = (stats(&g), stats(&rise), stats(covered));
            let verdict = if sg.count == 0 {
                "not applied: no reading of G".to_owned()
            } else if sg.median < Q_A4_MOOT_SHARE * freed_mib {
                format!(
                    "moot: G is under {Q_A4_MOOT_SHARE} of the memory freed; what stayed in the \
                     footprint is Q-A3's"
                )
            } else if scovered.count == 0 {
                "not applied: the reclaimable memory could not be read".to_owned()
            } else if scovered.median >= Q_A4_COVER_SHARE {
                "reusable stays".to_owned()
            } else {
                "the question goes up to the maintainer".to_owned()
            };
            let mode = c.params["mode"].as_str().unwrap_or("");
            json!({
                "mode": mode,
                "ruled": mode == Q_A4_MODE,
                "processes": footprint.len(),
                "g_mib": sg.to_json(),
                "reclaimable_rise_mib": srise.to_json(),
                "covered_share_of_g": scovered.to_json(),
                "verdict": verdict,
            })
        })
        .collect();
    json!({
        "source": "the demand, docs/plan/P1-bancs-preparatoires/core.md, Q-A4; its thresholds as given there",
        "rule": "G = F - R (footprint given back less resident size given back, at the instant below); « reusable » stays if the rise of Reclaimable (/usr/bin/footprint, before the allocation to that instant) covers at least cover_share of G; otherwise the question goes up to the maintainer; moot if G is under moot_share of the memory freed. Read on the medians over the processes, mode active; idle for information",
        "cover_share": Q_A4_COVER_SHARE,
        "moot_share": Q_A4_MOOT_SHARE,
        "variant": Q_A4_VARIANT,
        "mode_ruled": Q_A4_MODE,
        "at_ms": last,
        "freed_mib": freed_mib,
        "rows": rows,
        "why_no_ruling": if rows.is_empty() {
            json!(format!("{Q_A4_VARIANT} ran no A5"))
        } else if !rows.iter().any(|r| r["ruled"] == json!(true)) {
            json!(format!("the mode {Q_A4_MODE} did not run: no row is ruled"))
        } else {
            Value::Null
        },
    })
}

/// One comparison. Its ratio is written only when the median of `a` is above the resolution of
/// its metric (the step of the clock over the operations one timing holds); both medians at or
/// below their resolution are `below the clock step`, whatever their gap.
fn pair(question: &str, a: &Merged, b: &Merged, metric: &str, sa: &Stats, sb: &Stats) -> Value {
    let resolution = |c: &Merged| c.resolutions.get(metric).copied().unwrap_or(0.0);
    let (ra, rb) = (resolution(a), resolution(b));
    let (a_resolved, b_resolved) = (sa.median > ra, sb.median > rb);
    let noise = 2.0 * sa.iqr().max(sb.iqr());
    let verdict = if !a_resolved && !b_resolved {
        "below the clock step"
    } else if (sa.median - sb.median).abs() <= noise {
        "in the noise"
    } else if sa.median < sb.median {
        "a faster"
    } else {
        "b faster"
    };
    let (ratio, ratio_note) = if a_resolved {
        (json!(sb.median / sa.median), Value::Null)
    } else {
        (
            Value::Null,
            json!(format!(
                "the median of a ({}) is at or below the resolution of {metric} ({ra})",
                sa.median
            )),
        )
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
        "resolution_a": ra,
        "resolution_b": rb,
        "ratio_b_over_a": ratio,
        "ratio_not_written_because": ratio_note,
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
            &[("T3DD_PREP_MEMOIRE_A5_PROCESSES", "9")],
            &[("T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES", "9")],
            &[("T3DD_PREP_MEMOIRE_A3_CYCLES", "5")],
            &[("T3DD_PREP_MEMOIRE_B_FRAMES", "5")],
            // Nothing to run: the system's build runs no part B.
            &[
                ("T3DD_PREP_MEMOIRE_VARIANTS", "system"),
                ("T3DD_PREP_MEMOIRE_PARTS", "B"),
            ],
        ] {
            assert!(read_params(&lookup(bad), false).is_err(), "{bad:?}");
        }
        assert!(read_params(&lookup(&[("T3DD_PREP_MEMOIRE_SAMPLES", "6")]), true).is_ok());
        // A floor holds only when a part it concerns runs: A1 alone takes no share of the
        // processes of D1's monotony.
        let a1_over = |parts: &str| {
            read_params(
                &lookup(&[
                    ("T3DD_PREP_MEMOIRE_PARTS", parts),
                    ("T3DD_PREP_MEMOIRE_RUNS", "11"),
                    ("T3DD_PREP_MEMOIRE_ROUNDS", "1"),
                ]),
                false,
            )
        };
        assert!(a1_over("A1").is_ok());
        assert!(a1_over("A1,D1").is_err());
        // B's frames: those of the builds that count only where one runs B, and the others'
        // only where a build that does not count runs it.
        let b_in = |variants: &str, variable: &str| {
            read_params(
                &lookup(&[
                    ("T3DD_PREP_MEMOIRE_VARIANTS", variants),
                    ("T3DD_PREP_MEMOIRE_PARTS", "B"),
                    (variable, "1"),
                ]),
                false,
            )
        };
        assert!(b_in("mimalloc3", "T3DD_PREP_MEMOIRE_B_COUNT_FRAMES").is_ok());
        assert!(b_in("mimalloc3", "T3DD_PREP_MEMOIRE_B_FRAMES").is_err());
        assert!(b_in("count-cap", "T3DD_PREP_MEMOIRE_B_FRAMES").is_ok());
        assert!(b_in("count-cap", "T3DD_PREP_MEMOIRE_B_COUNT_FRAMES").is_err());
        // Two sizes in turn: read in their order, equal ones kept.
        for (given, read) in [
            ("139264,122880", [139_264, 122_880]),
            ("4096,4096", [4096, 4096]),
        ] {
            let p = read_params(&lookup(&[("T3DD_PREP_MEMOIRE_A3_ALTERNATE", given)]), false);
            assert_eq!(
                p.ok().map(|p| p.values["a3_alternate"].clone()),
                Some(json!(read))
            );
        }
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
        let launches: Vec<(u64, Launch)> = (0..3)
            .flat_map(|run| plan_launches(&p, run).into_iter().map(move |l| (run, l)))
            .collect();
        let of = |variant: &str, label: &str| -> Vec<Value> {
            launches
                .iter()
                .filter(|(_, l)| l.variant.name == variant && l.label.contains(label))
                .map(|(run, l)| launch_params(&p, l, *run))
                .collect()
        };
        let counting = of("count-cap", "counting-a1");
        assert_eq!(counting.len(), 3);
        let total: u64 = counting.iter().filter_map(|v| v["samples"].as_u64()).sum();
        assert_eq!(total, 21);
        assert_eq!(counting[0]["a_threads"], json!([1, 8]));
        assert_eq!(counting[0]["a_set"], json!("counting"));
        assert_eq!(counting[0]["allocator"], json!("count-cap"));
        assert_ne!(counting[0]["order_seed"], counting[1]["order_seed"]);
        // The same launch of A1 at the counting threads in the builds Q-E compares.
        for variant in [
            "system",
            "mimalloc3",
            "count-stats-alloc",
            "count-allocation-counter",
        ] {
            assert_eq!(of(variant, "counting-a1").len(), 3, "{variant}");
        }
        assert!(of("mimalloc2", "counting-a1").is_empty());
        // The same launch of A1 to A4 for the five allocators, none for a counter.
        for variant in ["system", "mimalloc3", "mimalloc2", "snmalloc", "jemalloc"] {
            let a = of(variant, "allocators");
            assert_eq!(a.len(), 3, "{variant}");
            assert_eq!(a[0]["parts"], json!(["A1", "A2", "A3", "A4"]), "{variant}");
            let cycles: u64 = a.iter().filter_map(|v| v["a3_cycles"].as_u64()).sum();
            assert_eq!(cycles, 1000);
        }
        assert!(of("count-cap", "allocators").is_empty());
        // The monotony of D1 in fresh processes of its own, its calls split between them.
        let monotony = of("mimalloc3", "d1-monotony");
        assert_eq!(monotony.len(), 10);
        let calls: u64 = monotony
            .iter()
            .filter_map(|v| v["d1_monotony_calls"].as_u64())
            .sum();
        assert_eq!(calls, 100_000_000);
        assert_eq!(
            of("mimalloc3", "-parts")[0]["parts"],
            json!(["B", "C", "D1", "D2", "F", "G"])
        );
        assert_eq!(of("system", "a5-").len(), 20);
    }

    #[test]
    fn a6_alone_runs_no_a5() {
        let p = read_params(
            &lookup(&[
                ("T3DD_PREP_MEMOIRE_VARIANTS", "system"),
                ("T3DD_PREP_MEMOIRE_PARTS", "A6"),
            ]),
            false,
        );
        let Some(p) = p.ok() else {
            panic!("refused");
        };
        let launches = plan_launches(&p, 0);
        assert!(!launches.is_empty());
        assert!(launches.iter().all(|l| l.parts == ["A6"]));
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
                ("CMAKE", "/opt/cmake"),
                ("AARCH64_APPLE_DARWIN_CC", "clang"),
                ("CPATH", "/include"),
                ("TARGET_RANLIB", "ranlib"),
                ("RANLIB_aarch64-apple-darwin", "ranlib"),
                ("CXXSTDLIB", "c++"),
                ("BINDGEN_EXTRA_CLANG_ARGS", "-I/x"),
                ("LIBCLANG_PATH", "/lib"),
                ("LLVM_CONFIG_PATH", "/bin/llvm-config"),
            ])),
            Err(vec![
                "AARCH64_APPLE_DARWIN_CC".to_owned(),
                "BINDGEN_EXTRA_CLANG_ARGS".to_owned(),
                "CC".to_owned(),
                "CMAKE".to_owned(),
                "CPATH".to_owned(),
                "CXXSTDLIB".to_owned(),
                "LIBCLANG_PATH".to_owned(),
                "LLVM_CONFIG_PATH".to_owned(),
                "MIMALLOC_PURGE_DELAY".to_owned(),
                "MallocNanoZone".to_owned(),
                "RANLIB_aarch64-apple-darwin".to_owned(),
                "RUSTFLAGS".to_owned(),
                "TARGET_RANLIB".to_owned(),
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
    fn the_builds_share_one_build_folder_and_keep_their_programs_apart() {
        let (system, m3) = (build_args(&VARIANTS[0]), build_args(&VARIANTS[1]));
        let shared = format!("build.build-dir=\"{KERNELS_TO_ROOT}/{BUILD_FOLDER}/{SHARED_BUILD}\"");
        assert!(system.contains(&shared) && m3.contains(&shared));
        let target = |args: &[String]| {
            args.iter()
                .position(|a| a == "--target-dir")
                .and_then(|i| args.get(i + 1).cloned())
        };
        assert_ne!(target(&system), target(&m3));
        assert!(replay_build(&VARIANTS[1]).contains("build.build-dir"));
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
        let h: BTreeMap<u64, (u64, u64)> = [(10, (11, 50)), (20, (22, 49)), (1000, (1016, 1))]
            .into_iter()
            .collect();
        // An exact bucket (one ns wide) is its own value; a wider one, its middle.
        let s = Stats::of_histogram(&h);
        assert!(s.median == 10.0 && s.q3 == 21.0 && s.p99 == 21.0 && s.max == 1008.0);
        // An empty histogram (no write lost) is kept, its count 0.
        let s = Stats::of_histogram(&BTreeMap::new());
        assert!(s.count == 0 && s.median.is_nan());
        // Every reading failed: kept, its count 0.
        let s = Stats::of_samples(&[f64::NAN]);
        assert!(s.as_ref().is_some_and(|s| s.count == 0 && s.failed == 1));
        assert!(s.is_some_and(|s| s.to_json()["median"].is_null()));
        assert!(Stats::of_samples(&[]).is_none());
    }

    #[test]
    fn comparisons_pair_the_same_parameters_only() {
        let case = |variant: &'static str, candidate: &str, threads: u64, median: f64| {
            let mut m = Merged::new(
                variant,
                &json!({
                    "id": format!("A1/{candidate}/{threads}"), "part": "A1", "candidate": candidate,
                    "params": { "bytes": 16, "set": "allocators", "threads": threads },
                }),
            );
            m.samples.insert("ns_per_pair".into(), vec![median; 5]);
            m.resolutions.insert("ns_per_pair".into(), 6.0);
            m.finish();
            m
        };
        let cases = [
            case("system", "system", 8, 10.0),
            case("mimalloc3", "mimalloc3", 8, 5.0),
            case("mimalloc3", "mimalloc3", 4, 5.0),
            case("system", "system", 4, 10.0),
            case("mimalloc2", "mimalloc2", 8, 4.0),
        ];
        let refs: Vec<&Merged> = cases.iter().collect();
        let (comparisons, unanswered) = compare(&refs);
        let found: Vec<&Value> = comparisons
            .iter()
            .filter(|c| c["question"] == "Q-A1")
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["verdict"], "b faster");
        assert_eq!(found[0]["params"]["threads"], 8);
        assert_eq!(found[0]["ratio_b_over_a"], json!(0.5));
        // mimalloc 2 at 4 ns, under the resolution of 6 ns: no ratio, and the reason.
        let q_a2: Vec<&Value> = comparisons
            .iter()
            .filter(|c| c["question"] == "Q-A2")
            .collect();
        assert_eq!(q_a2.len(), 1);
        assert!(q_a2[0]["ratio_b_over_a"].is_null());
        assert!(q_a2[0]["ratio_not_written_because"].is_string());
        // Q-A1 on A2 was never run: said, not left out.
        assert!(
            unanswered
                .iter()
                .any(|u| u["question"] == "Q-A1" && u["part"] == "A2")
        );
    }

    #[test]
    fn q_a4_reads_g_and_what_is_held_reclaimable() {
        let Some(p) = read_params(&lookup(&[]), false).ok() else {
            panic!("defaults refused");
        };
        // 1 GiB freed; G = 900 - 10 = 890 MiB; the rise of Reclaimable covers 850 of it or 400.
        let case = |mode: &str, after: f64| {
            let mut m = Merged::new(
                "mimalloc3",
                &json!({ "id": format!("A5/{mode}"), "part": "A5", "candidate": "mimalloc3",
                         "params": { "mode": mode } }),
            );
            for (name, value) in [
                ("returned_mib_footprint_at_5000ms", 900.0),
                ("returned_mib_resident_at_5000ms", 10.0),
                ("reclaimable_before_allocation_mib", 0.0),
                ("reclaimable_at_5000ms_mib", after),
                (
                    "reclaimable_gain_share_of_kept_resident_at_5000ms",
                    after / 890.0,
                ),
            ] {
                m.samples.insert(name.into(), vec![value; 3]);
            }
            m
        };
        let cases = [case("active", 850.0), case("idle", 400.0)];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = reusable_rule(&refs, &p);
        assert_eq!(rule["at_ms"], json!(5000));
        assert_eq!(rule["rows"][0]["verdict"], json!("reusable stays"));
        assert_eq!(rule["rows"][0]["ruled"], json!(true));
        assert!(rule["why_no_ruling"].is_null());
        // The mode the rule reads did not run: said.
        let rule_idle = reusable_rule(&refs[1..], &p);
        assert!(
            rule_idle["why_no_ruling"]
                .as_str()
                .is_some_and(|w| w.contains("did not run"))
        );
        assert!(
            reusable_rule(&[], &p)["why_no_ruling"]
                .as_str()
                .is_some_and(|w| w.contains("ran no A5"))
        );
        assert_eq!(
            rule["rows"][1]["verdict"],
            json!("the question goes up to the maintainer")
        );
        // G under a tenth of the memory freed: moot.
        let mut small = case("active", 0.0);
        small
            .samples
            .insert("returned_mib_footprint_at_5000ms".into(), vec![50.0; 3]);
        small.samples.insert(
            "reclaimable_gain_share_of_kept_resident_at_5000ms".into(),
            vec![f64::NAN; 3],
        );
        let rule = reusable_rule(&[&small], &p);
        assert!(
            rule["rows"][0]["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("moot"))
        );
        // The tool failed: the reading is kept, its count 0, the rule not applied.
        let mut failed = case("active", 0.0);
        for name in [
            "reclaimable_at_5000ms_mib",
            "reclaimable_gain_share_of_kept_resident_at_5000ms",
        ] {
            failed.samples.insert(name.into(), vec![f64::NAN; 3]);
        }
        let rule = reusable_rule(&[&failed], &p);
        assert_eq!(rule["rows"][0]["covered_share_of_g"]["count"], json!(0));
        assert!(
            rule["rows"][0]["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("not applied"))
        );
    }

    #[test]
    fn the_way_back_to_the_root_matches_the_folder_of_the_loads() {
        assert_eq!(
            KERNELS_TO_ROOT.split('/').count(),
            Path::new(KERNELS).components().count()
        );
    }

    #[test]
    fn the_launch_order_is_drawn_from_the_seed_and_samples_split() {
        let mut order: Vec<u32> = (0..8).collect();
        Rng(1).shuffle(&mut order);
        let mut again: Vec<u32> = (0..8).collect();
        Rng(1).shuffle(&mut again);
        assert_eq!(order, again);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..8).collect::<Vec<_>>());
        assert_eq!((0..3).map(|r| split(1000, 3, r)).sum::<u64>(), 1000);
    }
}
