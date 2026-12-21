//! The command of the preparatory bench `prep-memoire`: the global allocators, the arenas of a
//! task, the pools, the clock, the reading of the memory pressure, the counting allocators, the
//! hash tables and the queues of a log, compared on the measuring machine (README.md of the
//! bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire -- [--trial] [--output <file>]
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
//!   comparisons the demand's questions read, each verdict by the common noise rule of
//!   `bench_runner` (`noise_gap`).

#[path = "../kernels/src/bucket.rs"]
mod bucket;
// The names the loads and the command both write, one file for both.
#[path = "../kernels/src/fields.rs"]
mod fields;
/// The one variable of mimalloc the bench gives ([`PURGE_DELAY_VARIABLE`]), and only to the
/// process of a launch of the mode `purge-zero` (by `Command::env`, never to itself nor to a
/// build): the purge delay at zero, « purge directly » in `mi_arena_schedule_purge` of `arena.c`
/// in the copy of mimalloc 3 that `libmimalloc-sys` 0.1.49 embeds. The command still refuses every
/// `MIMALLOC_*` of its caller ([`MIMALLOC_PREFIX`]); the result writes this exception
/// (`result.environment_set_by_the_bench`).
#[path = "../kernels/src/purge.rs"]
mod purge;

use purge::{MIMALLOC_PREFIX, PURGE_DELAY_VARIABLE, PURGE_DELAY_ZERO};

use bench_runner::{
    Bench, CheckedBuild, Context, CpuLevel, Gap, PINNED_RELEASE, Replays, SplitMix64, Stop,
    TimedProgram, VariantOutput, chosen_part, named_level, noise_gap,
    noise_rule_text_with_the_clock, noise_threshold, quantile, setting_text, text_in,
};
use bucket::bucket_value;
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

const ALLOCATOR_PARTS: &[&str] = &[
    fields::A1,
    fields::A2,
    fields::A3,
    fields::A4,
    fields::A5,
    fields::A6,
];
const COUNTING_PARTS: &[&str] = &[fields::A1, fields::B, fields::D2, fields::E];
/// `cap` counts the bytes of the whole process from its very first allocation: its build also
/// reads A6 in fresh processes, where the loads publish what Rust's start-up allocated before
/// `main` (`bytes_allocated_before_main`).
const COUNT_CAP_PARTS: &[&str] = &[fields::A1, fields::A6, fields::B, fields::D2, fields::E];

const VARIANTS: [Variant; 8] = [
    Variant {
        name: fields::SYSTEM,
        feature: "",
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: true,
        mimalloc_major: None,
    },
    Variant {
        name: fields::MIMALLOC3,
        feature: fields::MIMALLOC3,
        parts: &[
            fields::A1,
            fields::A2,
            fields::A3,
            fields::A4,
            fields::A5,
            fields::A6,
            fields::B,
            fields::C,
            fields::D1,
            fields::D2,
            fields::F,
            fields::G,
        ],
        counting: false,
        counting_a1: true,
        mimalloc_major: Some(3),
    },
    Variant {
        name: fields::MIMALLOC2,
        feature: fields::MIMALLOC2,
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: false,
        mimalloc_major: Some(2),
    },
    Variant {
        name: fields::SNMALLOC,
        feature: fields::SNMALLOC,
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: false,
        mimalloc_major: None,
    },
    Variant {
        name: fields::JEMALLOC,
        feature: fields::JEMALLOC,
        parts: ALLOCATOR_PARTS,
        counting: false,
        counting_a1: false,
        mimalloc_major: None,
    },
    Variant {
        name: fields::COUNT_CAP,
        feature: fields::COUNT_CAP,
        parts: COUNT_CAP_PARTS,
        counting: true,
        counting_a1: true,
        mimalloc_major: Some(3),
    },
    Variant {
        name: fields::COUNT_STATS_ALLOC,
        feature: fields::COUNT_STATS_ALLOC,
        parts: COUNTING_PARTS,
        counting: true,
        counting_a1: true,
        mimalloc_major: None,
    },
    Variant {
        name: fields::COUNT_ALLOCATION_COUNTER,
        feature: fields::COUNT_ALLOCATION_COUNTER,
        parts: COUNTING_PARTS,
        counting: true,
        counting_a1: true,
        mimalloc_major: None,
    },
];

/// Every part, in the order of the demand.
const ALL_PARTS: [&str; 13] = [
    fields::A1,
    fields::A2,
    fields::A3,
    fields::A4,
    fields::A5,
    fields::A6,
    fields::B,
    fields::C,
    fields::D1,
    fields::D2,
    fields::E,
    fields::F,
    fields::G,
];

/// The modes of A5: the process sleeps between its readings, or keeps allocating a little.
const A5_MODES: [&str; 2] = [fields::IDLE, fields::ACTIVE];

/// The two complements of the measure of 2026-11-18 (DEC-129; README.md, « Les deux
/// compléments »), chosen by `T3DD_PREP_MEMOIRE_COMPLEMENTS`: none, the first measure, whole.
/// `q-a2`: mimalloc 3 against mimalloc 2 on a quiet machine (A1, A2, and A5 for the condition
/// on the memory); `q-a3-bis`: what a purge provoked gives back, and what it costs (A5 in the
/// modes `purge-zero` and `nudge`; A3 and A4 at the default delay and at zero).
const COMPLEMENT_VERSIONS: &str = "q-a2";
const COMPLEMENT_RETURN: &str = "q-a3-bis";
const COMPLEMENTS: [&str; 2] = [COMPLEMENT_VERSIONS, COMPLEMENT_RETURN];
/// The builds of complement 1, and its parts (A6 is read in every process of A5).
const VERSIONS_VARIANTS: [&str; 2] = [fields::MIMALLOC3, fields::MIMALLOC2];
const VERSIONS_PARTS: [&str; 3] = [fields::A1, fields::A2, fields::A5];
/// The build of complement 2, its parts, and its modes of A5, in the order of question 11 of
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (the delay at zero first, then the nudge).
const RETURN_VARIANT: &str = fields::MIMALLOC3;
const RETURN_PARTS: [&str; 3] = [fields::A3, fields::A4, fields::A5];
const RETURN_MODES: [&str; 2] = [fields::PURGE_ZERO, fields::NUDGE];
/// Every mode of A5 a run may hold, for the names it writes.
const ALL_A5_MODES: [&str; 4] = [
    fields::IDLE,
    fields::ACTIVE,
    fields::PURGE_ZERO,
    fields::NUDGE,
];

/// Fixed (math): what the number of a pass is multiplied by before it is mixed (exclusive or)
/// with the seed, to draw the order of its launches: it sets the order of each pass apart from
/// the others. Any odd number would do (an odd multiplier keeps two passes apart); part of what
/// the order is, not a setting.
const PASS_MIX: u64 = 0x2545_F491_4F6C_DD1D;

/// The result of the first measure, and of the complements (`--output` writes elsewhere): the
/// published file of each when it is whole, otherwise named after what is measured
/// ([`Params::variant_parts`]).
static FIRST_OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));
static COMPLEMENTS_OUTPUT: VariantOutput =
    VariantOutput::new(bench_runner::result_file!("P1", "-suite"));

/// The candidate of A3 and A4 in a launch of the mode `purge-zero`: the build's allocator and
/// the suffix of `kernels/src/global.rs` (`PURGE_ZERO_SUFFIX`).
const PURGE_ZERO_CANDIDATE: &str = "mimalloc3-purge-zero";

/// The parts of A that a launch of the allocators runs together, the same in every build.
const ALLOCATOR_LOADS: [&str; 4] = [fields::A1, fields::A2, fields::A3, fields::A4];
/// The parts run together in a launch of their own, besides A, in the builds that have them.
const OTHER_PARTS: [&str; 7] = [
    fields::B,
    fields::C,
    fields::D1,
    fields::D2,
    fields::E,
    fields::F,
    fields::G,
];

/// The folder of the loads, relative to the root, and the build folders relative to it: one
/// target folder per build (`<BUILD_FOLDER>/<build>`, which holds its program), over one build
/// folder of intermediate files shared by every build (`<BUILD_FOLDER>/<SHARED_BUILD>`, where
/// Cargo keeps the artifacts of different features apart and builds what they share once).
const KERNELS_BUILD: TimedProgram<'static> = bench_runner::timed_program!("kernels", &[]);
const KERNELS: &str = KERNELS_BUILD.folder;
const BUILD_FOLDER: &str = KERNELS_BUILD.build_folder;
const SHARED_BUILD: &str = "shared";

/// The program the bench runs and measures, as `ps` names it.
const KERNELS_PROGRAM: &str = KERNELS_BUILD.program;

// Beside what changes a Rust build (`bench_runner::changes_a_build`), this bench refuses the C
// tools and their flags (`C_BUILD_VARIABLES`): mimalloc, snmalloc and jemalloc are C libraries
// built by their build scripts, which read them; and it records the jobs shared with another
// build tool (`JOB_SHARING_VARIABLES`).

/// Beyond the lists of `bench_runner`: what else changes the build of a C allocator, or an
/// allocator while it runs (its options read from the environment, a library put before it).
/// Refused.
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
/// The beginnings of the names refused, as written (case counts). The options of mimalloc are
/// refused apart, whatever their case ([`MIMALLOC_PREFIX`]).
const ALLOCATOR_CHANGING_PREFIXES: [&str; 15] = [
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
    "SNMALLOC_",
    "Malloc",
];

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `a1_batch`.
const A1_BATCH_VAR: &str = "T3DD_PREP_MEMOIRE_A1_BATCH";
/// The variable of the setting `a1_sizes`.
const A1_SIZES_VAR: &str = "T3DD_PREP_MEMOIRE_A1_SIZES";
/// The variable of the setting `a2_pairs`.
const A2_PAIRS_VAR: &str = "T3DD_PREP_MEMOIRE_A2_PAIRS";
/// The variable of the setting `a3_alternate`.
const A3_ALTERNATE_VAR: &str = "T3DD_PREP_MEMOIRE_A3_ALTERNATE";
/// The variable of the setting `a3_cycles`.
const A3_CYCLES_VAR: &str = "T3DD_PREP_MEMOIRE_A3_CYCLES";
/// The variable of the setting `a5_block_bytes`.
const A5_BLOCK_BYTES_VAR: &str = "T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES";
/// The variable of the setting `a5_bytes`.
const A5_BYTES_VAR: &str = "T3DD_PREP_MEMOIRE_A5_BYTES";
/// The variable of the setting `a5_modes`.
const A5_MODES_VAR: &str = "T3DD_PREP_MEMOIRE_A5_MODES";
/// The variable of the setting `a5_nudge_delay_ms`.
const A5_NUDGE_DELAY_MS_VAR: &str = "T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS";
/// The variable of the setting `a5_processes`.
const A5_PROCESSES_VAR: &str = "T3DD_PREP_MEMOIRE_A5_PROCESSES";
/// The variable of the setting `a5_times_ms`.
const A5_TIMES_MS_VAR: &str = "T3DD_PREP_MEMOIRE_A5_TIMES_MS";
/// The variable of the setting `a_threads`.
const A_THREADS_VAR: &str = "T3DD_PREP_MEMOIRE_A_THREADS";
/// The variable of the setting `b_count_frames`.
const B_COUNT_FRAMES_VAR: &str = "T3DD_PREP_MEMOIRE_B_COUNT_FRAMES";
/// The variable of the setting `b_frames`.
const B_FRAMES_VAR: &str = "T3DD_PREP_MEMOIRE_B_FRAMES";
/// The variable of the setting `b_small_slice_max`.
const B_SMALL_SLICE_MAX_VAR: &str = "T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MAX";
/// The variable of the setting `b_small_slice_min`.
const B_SMALL_SLICE_MIN_VAR: &str = "T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MIN";
/// The variable of the setting `complements`.
const COMPLEMENTS_VAR: &str = "T3DD_PREP_MEMOIRE_COMPLEMENTS";
/// The variable of the setting `d1_monotony_calls`.
const D1_MONOTONY_CALLS_VAR: &str = "T3DD_PREP_MEMOIRE_D1_MONOTONY_CALLS";
/// The variable of the setting `d1_monotony_processes`.
const D1_MONOTONY_PROCESSES_VAR: &str = "T3DD_PREP_MEMOIRE_D1_MONOTONY_PROCESSES";
/// The variable of the setting `d2_sysctl_name`.
const D2_SYSCTL_NAME_VAR: &str = "T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME";
/// The variable of the setting `parts`.
const PARTS_VAR: &str = "T3DD_PREP_MEMOIRE_PARTS";
/// The variable of the setting `samples`.
const SAMPLES_VAR: &str = "T3DD_PREP_MEMOIRE_SAMPLES";
/// The variable of the setting `variants`.
const VARIANTS_VAR: &str = "T3DD_PREP_MEMOIRE_VARIANTS";

/// A setting of the bench: its variable, its key in the parameters of the loads, its default,
/// and its least value (for a list, of each item).
struct Setting {
    variable: &'static str,
    key: &'static str,
    default: SettingDefault,
    least: u64,
    /// For a list, its default when complements are chosen (`T3DD_PREP_MEMOIRE_COMPLEMENTS`),
    /// where it differs from the first measure's.
    complements_default: Option<&'static [u64]>,
}

impl Setting {
    /// This setting, with `default` as its default when complements are chosen.
    const fn for_complements(self, default: &'static [u64]) -> Self {
        Setting {
            complements_default: Some(default),
            ..self
        }
    }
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
        complements_default: None,
    }
}

const fn text(variable: &'static str, key: &'static str, default: &'static str) -> Setting {
    Setting {
        variable,
        key,
        default: SettingDefault::Text(default),
        least: 0,
        complements_default: None,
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
        complements_default: None,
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
        complements_default: None,
    }
}

/// The object sizes the loads build (`with_words!` in `kernels/src/main.rs`).
const OBJECT_SIZES: [u64; 6] = [16, 32, 64, 128, 256, 512];

/// Every setting of the bench but the lists of names (`T3DD_PREP_MEMOIRE_COMPLEMENTS`,
/// `T3DD_PREP_MEMOIRE_VARIANTS`, `T3DD_PREP_MEMOIRE_PARTS`, `T3DD_PREP_MEMOIRE_A5_MODES`), each
/// read apart by [`read_params`]. The whole numbers marked « over all runs » are split between the
/// launches of a build; the others hold in each launch.
const SETTINGS: [Setting; 57] = [
    whole("T3DD_PREP_MEMOIRE_RUNS", "runs", 3, 1),
    whole(
        "T3DD_PREP_MEMOIRE_LAUNCH_PAUSE_MS",
        "launch_pause_ms",
        2000,
        0,
    ),
    // Over all runs; per case, and per thread for a threaded load. Its least is checked apart
    // (10 for a measure).
    whole(SAMPLES_VAR, "samples_total", 21, 1),
    whole("T3DD_PREP_MEMOIRE_ROUNDS", fields::ROUNDS, 2, 1),
    whole("T3DD_PREP_MEMOIRE_SAMPLE_MS", fields::SAMPLE_MS, 10, 1),
    whole("T3DD_PREP_MEMOIRE_WARMUP_MS", fields::WARMUP_MS, 100, 1),
    whole("T3DD_PREP_MEMOIRE_SEED", fields::SEED, 20_261_117, 0),
    list(A_THREADS_VAR, fields::A_THREADS, &[1, 4, 8, 12], 1),
    list(
        "T3DD_PREP_MEMOIRE_COUNTING_THREADS",
        "counting_threads",
        &[1, 8],
        1,
    ),
    // Complement 1 adds 512 and 4 096 bytes: whether the gap of mimalloc 3 follows the size of a
    // page (README.md, « Complément 1 »).
    list(A1_SIZES_VAR, fields::A1_SIZES, &[16, 64, 256, 1024], 1)
        .for_complements(&[16, 64, 256, 512, 1024, 4096]),
    // The allocations of a batch of A1; complement 1 runs three.
    list(A1_BATCH_VAR, fields::A1_BATCHES, &[1000], 1).for_complements(&[100, 1000, 10_000]),
    list(A2_PAIRS_VAR, fields::A2_PAIRS, &[1, 4], 1),
    whole(
        "T3DD_PREP_MEMOIRE_A2_QUEUE_CAPACITY",
        fields::A2_QUEUE_CAPACITY,
        1024,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_A2_OBJECTS_PER_SAMPLE",
        fields::A2_OBJECTS_PER_SAMPLE,
        10_000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_A2_WARMUP_SAMPLES",
        fields::A2_WARMUP_SAMPLES,
        3,
        0,
    ),
    list(
        "T3DD_PREP_MEMOIRE_A3_TARGETS",
        fields::A3_TARGETS,
        &[262_144, 4_194_304, 67_108_864],
        1,
    ),
    ordered_list(
        A3_ALTERNATE_VAR,
        fields::A3_ALTERNATE,
        &[122_880, 139_264],
        1,
    ),
    // Over all runs, per thread.
    whole(A3_CYCLES_VAR, fields::A3_CYCLES, 1000, 1),
    whole(
        "T3DD_PREP_MEMOIRE_A3_WARMUP_CYCLES",
        fields::A3_WARMUP_CYCLES,
        3,
        0,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_A3_PUSH_BYTES",
        fields::A3_PUSH_BYTES,
        4096,
        1,
    ),
    whole(A5_BYTES_VAR, fields::A5_BYTES, 1 << 30, 1),
    whole(A5_BLOCK_BYTES_VAR, fields::A5_BLOCK_BYTES, 65_536, 1),
    list(
        A5_TIMES_MS_VAR,
        fields::A5_TIMES_MS,
        &[0, 10, 100, 1000, 1500, 5000],
        0,
    ),
    // Over all runs, per build and per mode: fresh processes of A5, each one also reads A6.
    whole(A5_PROCESSES_VAR, "a5_processes", 10, 1),
    whole(
        "T3DD_PREP_MEMOIRE_A5_ACTIVITY_MS",
        fields::A5_ACTIVITY_MS,
        1,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_A5_ACTIVITY_BYTES",
        fields::A5_ACTIVITY_BYTES,
        64,
        1,
    ),
    // The nudge of the mode `nudge` (complement 2): a block far above the size classes of
    // mimalloc, allocated and freed once the purge delay of mimalloc 3 (1 s) has passed.
    whole(
        "T3DD_PREP_MEMOIRE_A5_NUDGE_BYTES",
        fields::A5_NUDGE_BYTES,
        64 << 20,
        1,
    ),
    whole(A5_NUDGE_DELAY_MS_VAR, fields::A5_NUDGE_DELAY_MS, 1100, 0),
    list(
        "T3DD_PREP_MEMOIRE_B_COUNTS",
        fields::B_COUNTS,
        &[1000, 100_000],
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_B_SIZES",
        fields::B_SIZES,
        &[16, 64, 256],
        16,
    ),
    list(
        "T3DD_PREP_MEMOIRE_B_THREADS",
        fields::B_THREADS,
        &[1, 4, 8],
        1,
    ),
    // Over all runs.
    whole(B_FRAMES_VAR, fields::B_FRAMES, 1000, 1),
    // Over all runs, in the counting builds.
    whole(B_COUNT_FRAMES_VAR, fields::B_COUNT_FRAMES, 100, 1),
    whole(
        "T3DD_PREP_MEMOIRE_B_WARMUP_FRAMES",
        fields::B_WARMUP_FRAMES,
        20,
        0,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_B_FRAMES_PER_RESET_SAMPLE",
        fields::B_FRAMES_PER_RESET_SAMPLE,
        20,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_B_SMALL_SLICES",
        fields::B_SMALL_SLICES,
        16,
        0,
    ),
    whole(B_SMALL_SLICE_MIN_VAR, fields::B_SMALL_SLICE_MIN, 1024, 1),
    whole(B_SMALL_SLICE_MAX_VAR, fields::B_SMALL_SLICE_MAX, 4096, 1),
    whole(
        "T3DD_PREP_MEMOIRE_B_LARGE_SLICE",
        fields::B_LARGE_SLICE,
        1 << 20,
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_C_SIZES",
        fields::C_SIZES,
        &[16, 64, 256],
        16,
    ),
    list(
        "T3DD_PREP_MEMOIRE_C_COUNTS",
        fields::C_COUNTS,
        &[1024, 65_536, 1_048_576],
        2,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_C_BLOCK_BYTES",
        fields::C_BLOCK_BYTES,
        65_536,
        1,
    ),
    // Over all runs.
    whole(
        D1_MONOTONY_CALLS_VAR,
        fields::D1_MONOTONY_CALLS,
        100_000_000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_D1_MONOTONY_THREADS",
        fields::D1_MONOTONY_THREADS,
        8,
        1,
    ),
    // Over all runs: fresh processes of the monotony; the calls are split between them.
    whole(D1_MONOTONY_PROCESSES_VAR, "d1_monotony_processes", 10, 1),
    whole(
        "T3DD_PREP_MEMOIRE_D2_COUNT_READS",
        fields::D2_COUNT_READS,
        1000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_E_EXACT_BLOCKS",
        fields::E_EXACT_BLOCKS,
        1000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_E_EXACT_GROW_BYTES",
        fields::E_EXACT_GROW_BYTES,
        1 << 20,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_E_OTHER_THREADS",
        fields::E_OTHER_THREADS,
        7,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_E_BUSY_BYTES",
        fields::E_BUSY_BYTES,
        64,
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_F_COUNTS",
        fields::F_COUNTS,
        &[1024, 1_048_576],
        1,
    ),
    list(
        "T3DD_PREP_MEMOIRE_G_WRITERS",
        fields::G_WRITERS,
        &[1, 4, 8, 12],
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_G_WINDOW_MS",
        fields::G_WINDOW_MS,
        1000,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_G_RECORDS_PER_WRITER",
        fields::G_RECORDS_PER_WRITER,
        4096,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_G_PACKET_WRITES",
        fields::G_PACKET_WRITES,
        64,
        1,
    ),
    whole(
        "T3DD_PREP_MEMOIRE_G_SINGLE_EVERY",
        fields::G_SINGLE_EVERY,
        16,
        2,
    ),
    // The one text: the name of the pressure reading of D2.
    text(
        D2_SYSCTL_NAME_VAR,
        fields::D2_SYSCTL_NAME,
        "kern.memorystatus_vm_pressure_level",
    ),
];

/// The settings of the bench, as read.
struct Params {
    /// Every setting of [`SETTINGS`] by key.
    values: Map<String, Value>,
    variants: Vec<&'static Variant>,
    parts: Vec<&'static str>,
    /// The modes of A5 of the first measure; with complements, every mode they run (by build:
    /// [`Params::modes_of`]).
    a5_modes: Vec<&'static str>,
    /// The complements chosen; none for the first measure.
    complements: Vec<&'static str>,
}

/// Whether complement 1 is among `complements` and `variant` is one of its builds: the one
/// source of its builds, parts and modes, for the settings ([`read_params`]) and the launches.
fn runs_versions(complements: &[&str], variant: &str) -> bool {
    complements.contains(&COMPLEMENT_VERSIONS) && VERSIONS_VARIANTS.contains(&variant)
}

/// Whether complement 2 is among `complements` and `variant` is its build: the one source of its
/// builds, parts and modes.
fn runs_return(complements: &[&str], variant: &str) -> bool {
    complements.contains(&COMPLEMENT_RETURN) && variant == RETURN_VARIANT
}

/// What `complements` run in `variant`: for complement 1, `of_versions`; for complement 2,
/// `of_return`; both when both run there.
fn complement_lists(
    complements: &[&str],
    variant: &str,
    of_versions: &[&'static str],
    of_return: &[&'static str],
) -> Vec<&'static str> {
    let mut out = Vec::new();
    if runs_versions(complements, variant) {
        out.extend(of_versions);
    }
    if runs_return(complements, variant) {
        out.extend(of_return);
    }
    out
}

/// The parts `complements` run in `variant` (A6 is read in every process of A5).
fn complement_parts(complements: &[&str], variant: &str) -> Vec<&'static str> {
    complement_lists(complements, variant, &VERSIONS_PARTS, &RETURN_PARTS)
}

/// The modes of A5 `complements` run in `variant`: `idle` and `active` in the builds of
/// complement 1, `purge-zero` and `nudge` in the build of complement 2.
fn complement_modes(complements: &[&str], variant: &str) -> Vec<&'static str> {
    complement_lists(complements, variant, &A5_MODES, &RETURN_MODES)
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
    /// Whether this run is the complements (some chosen), not the first measure.
    fn complements(&self) -> bool {
        !self.complements.is_empty()
    }
    /// The result file, relative to the root, when `--output` is not given.
    fn output(&self) -> &'static VariantOutput {
        if self.complements() {
            &COMPLEMENTS_OUTPUT
        } else {
            &FIRST_OUTPUT
        }
    }
    /// What the result file adds to the published name: the complement alone, when one is left out;
    /// in the first measure, the builds, the parts, and the modes of A5 when it runs, each when some
    /// are left out.
    fn variant_parts(&self) -> Vec<String> {
        if self.complements() {
            return chosen_part(&COMPLEMENTS, &|name| self.chose(name))
                .into_iter()
                .collect();
        }
        let builds: Vec<&str> = VARIANTS.iter().map(|v| v.name).collect();
        let built = |name: &str| self.variants.iter().any(|v| v.name == name);
        let modes = |name: &str| !self.has(fields::A5) || self.a5_modes.contains(&name);
        [
            chosen_part(&builds, &built),
            chosen_part(&ALL_PARTS, &|part| self.has(part)),
            chosen_part(&A5_MODES, &modes),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
    fn chose(&self, complement: &str) -> bool {
        self.complements.contains(&complement)
    }
    /// The modes of A5 that `variant` runs: those of the settings for the first measure; with
    /// complements, `idle` and `active` in the builds of complement 1, `purge-zero` and `nudge`
    /// in the build of complement 2.
    fn modes_of(&self, variant: &Variant) -> Vec<&'static str> {
        if !self.complements() {
            return self.a5_modes.clone();
        }
        complement_modes(&self.complements, variant.name)
    }
    /// Whether complement 1 is chosen and `variant` is one of its builds.
    fn versions_in(&self, variant: &Variant) -> bool {
        runs_versions(&self.complements, variant.name)
    }
    /// Whether complement 2 is chosen and `variant` is its build.
    fn return_in(&self, variant: &Variant) -> bool {
        runs_return(&self.complements, variant.name)
    }
    /// The whole numbers of the list `key`.
    fn wholes(&self, key: &str) -> Vec<u64> {
        self.values
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect()
    }
}

#[derive(Default)]
struct PrepMemoire {
    params: Option<Params>,
    versions: Value,
    toolchain: Value,
    described: Map<String, Value>,
    /// Each variant built, by name, and its build as a line that runs again from the root.
    replays: Replays,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepMemoire::default())
}

impl PrepMemoire {
    fn params(&self) -> Result<&Params, Stop> {
        bench_runner::read_before(&self.params, bench_runner::THE_SETTINGS)
    }
}

/// A setting read from `lookup` as its default says: a whole number, a list of them separated
/// by commas, or a text. Unset, its default: with complements chosen, theirs if it has one.
fn read_setting(
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
    s: &Setting,
    complements: bool,
) -> Result<Value, Stop> {
    let mut given = lookup(s.variable)?;
    if let SettingDefault::List(d) | SettingDefault::Ordered(d) = s.default
        && given.is_some()
    {
        let default = s.complements_default.filter(|_| complements).unwrap_or(d);
        let default = bench_runner::joined(default, bench_runner::LIST_SEPARATOR);
        given = Some(bench_runner::list_text(s.variable, given, &default));
    }
    if given.is_none()
        && complements
        && let Some(default) = s.complements_default
    {
        return Ok(json!(default));
    }
    Ok(match (&s.default, given) {
        (SettingDefault::Whole(d), None) => json!(d),
        (SettingDefault::Whole(_), Some(text)) => {
            let given = |_: &str| Ok(Some(text.clone()));
            json!(bench_runner::whole_setting_in(
                &given, s.variable, s.least, s.least
            )?)
        }
        (SettingDefault::List(d) | SettingDefault::Ordered(d), None) => json!(d),
        (SettingDefault::List(_), Some(text)) => {
            json!(bench_runner::sorted_wholes_from(
                s.variable, &text, s.least
            )?)
        }
        (SettingDefault::Ordered(_), Some(text)) => {
            json!(bench_runner::listed_wholes_from(
                s.variable, &text, s.least
            )?)
        }
        (SettingDefault::Text(d), None) => json!(d),
        (SettingDefault::Text(_), Some(text)) if !text.trim().is_empty() => json!(text.trim()),
        (SettingDefault::Text(_), Some(_)) => {
            return Err(Stop::Usage(format!("{} is empty", s.variable)));
        }
    })
}

/// The variables of the lists of names that the complements fix themselves: refused with them.
const FIXED_BY_THE_COMPLEMENTS: [&str; 3] = [VARIANTS_VAR, PARTS_VAR, A5_MODES_VAR];

/// The settings of `bench/shared` left free with the complements: the pause after the build
/// loads nothing, and the load is checked after it all the same; how many programs the
/// conditions list changes no check; the changes of the clock read for its step and the factor
/// of the noise rule touch neither the wait for a machine at rest nor its check.
const FREE_SHARED_SETTINGS: &[bench_runner::SettingName] = &[
    bench_runner::COOLDOWN,
    bench_runner::LISTED,
    bench_runner::CLOCK_STEP_CHANGES,
    bench_runner::NOISE_IQR,
];

/// The settings of `bench/shared` that set the wait for a machine at rest or its check: every
/// one of `bench_runner::SETTINGS` but [`FREE_SHARED_SETTINGS`] (the load under which a run
/// starts, the longest wait and the pause between two looks, the compilers allowed or watched,
/// the programs that stop a run, and the thermal pressure allowed).
fn rest_check_settings() -> impl Iterator<Item = &'static bench_runner::SettingName> {
    bench_runner::SETTINGS
        .iter()
        .filter(|setting| !FREE_SHARED_SETTINGS.contains(setting))
}

/// The complements are read only on a machine at rest (their rules say so, `read_only_if`): a
/// measure of them (not a trial, [`read_params`] asks) runs with the wait for a machine at rest
/// and its check at their defaults, so it refuses each of [`rest_check_settings`] once set,
/// whatever its value. The first measure is not concerned.
fn refuse_rest_check_settings(
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
) -> Result<(), Stop> {
    for name in rest_check_settings().map(|setting| setting.variable) {
        if let Some(value) = lookup(name)? {
            return Err(Stop::Usage(format!(
                "{name}={value}: a measure of the complements runs with the check of a machine \
                 at rest at its defaults, since their rules are read only at rest; leave it \
                 unset, or try them with --trial"
            )));
        }
    }
    Ok(())
}

fn read_params(
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
    trial: bool,
) -> Result<Params, Stop> {
    let complements = match lookup(COMPLEMENTS_VAR)? {
        None => Vec::new(),
        Some(_) => bench_runner::known_names_in(lookup, COMPLEMENTS_VAR, &COMPLEMENTS)?,
    };
    let chose_complements = !complements.is_empty();
    if chose_complements && !trial {
        refuse_rest_check_settings(lookup)?;
    }
    let mut values = Map::new();
    for s in &SETTINGS {
        values.insert(
            s.key.to_owned(),
            read_setting(lookup, s, chose_complements)?,
        );
    }
    for key in [fields::B_SIZES, fields::C_SIZES] {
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
        .get(fields::A3_ALTERNATE)
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() != 2)
    {
        return Err(Stop::Usage(format!("{A3_ALTERNATE_VAR}: two sizes")));
    }
    // A5 allocates whole blocks: fewer bytes than one block would allocate nothing.
    if a5_allocated_bytes(&values) == 0 {
        return Err(Stop::Usage(format!(
            "{A5_BYTES_VAR} is below {A5_BLOCK_BYTES_VAR}: A5 allocates whole blocks, and would \
             allocate nothing"
        )));
    }
    if whole_in(&values, fields::B_SMALL_SLICE_MIN) > whole_in(&values, fields::B_SMALL_SLICE_MAX) {
        return Err(Stop::Usage(format!(
            "{B_SMALL_SLICE_MIN_VAR} is above {B_SMALL_SLICE_MAX_VAR}"
        )));
    }
    let (chosen, parts, a5_modes) = if chose_complements {
        for variable in FIXED_BY_THE_COMPLEMENTS {
            if lookup(variable)?.is_some() {
                return Err(Stop::Usage(format!(
                    "{variable}: the complements ({COMPLEMENTS_VAR}) choose their \
                     builds, parts and modes of A5 themselves; unset it"
                )));
            }
        }
        // The builds a complement runs, and what it runs in them: each read once, by
        // `runs_versions` and `runs_return`, which the launches read too.
        let variants: Vec<&'static str> = VARIANTS
            .iter()
            .map(|v| v.name)
            .filter(|&v| runs_versions(&complements, v) || runs_return(&complements, v))
            .collect();
        // What some build runs, gathered once per build, then put in the order of the lists.
        let in_some = |list: fn(&[&str], &str) -> Vec<&'static str>| -> Vec<&'static str> {
            variants
                .iter()
                .flat_map(|v| list(&complements, v))
                .collect()
        };
        let (some_parts, some_modes) = (in_some(complement_parts), in_some(complement_modes));
        let parts = ALL_PARTS
            .iter()
            .copied()
            .filter(|x| some_parts.contains(x))
            .collect();
        let modes = ALL_A5_MODES
            .iter()
            .copied()
            .filter(|x| some_modes.contains(x))
            .collect();
        (variants, parts, modes)
    } else {
        let variant_names: Vec<&'static str> = VARIANTS.iter().map(|v| v.name).collect();
        (
            bench_runner::known_names_in(lookup, VARIANTS_VAR, &variant_names)?,
            bench_runner::known_names_in(lookup, PARTS_VAR, &ALL_PARTS)?,
            bench_runner::known_names_in(lookup, A5_MODES_VAR, &A5_MODES)?,
        )
    };
    let p = Params {
        values,
        variants: VARIANTS
            .iter()
            .filter(|v| chosen.contains(&v.name))
            .collect(),
        parts,
        a5_modes,
        complements,
    };
    check_complements(&p, trial)?;
    if plan_launches(&p, 0).is_empty() {
        return Err(Stop::Usage(format!(
            "no build of {VARIANTS_VAR} runs a part of {PARTS_VAR}: nothing would be measured"
        )));
    }
    check_floors(&p, trial)?;
    Ok(p)
}

/// What the complements need of the settings. Always: the nudge due by the last reading of A5,
/// or it would never be made. For a measure (not a trial), the cases and the instant their
/// rules read ([`q_a2_combination`], [`q_a3_bis`]): a measure that could not apply them would be
/// spent for nothing; a trial may leave them out, and its rules then say « not applied ».
fn check_complements(p: &Params, trial: bool) -> Result<(), Stop> {
    let last = a5_last(p);
    let nudge = p.whole(fields::A5_NUDGE_DELAY_MS);
    if p.chose(COMPLEMENT_RETURN) && nudge > last {
        return Err(Stop::Usage(format!(
            "{A5_NUDGE_DELAY_MS_VAR} ({nudge}) is after the last reading of {A5_TIMES_MS_VAR} \
             ({last}): the nudge would never be made"
        )));
    }
    if trial {
        return Ok(());
    }
    let missing = |variable: &str, key: &str, needed: &[u64]| -> Result<(), Stop> {
        let have = p.wholes(key);
        let absent: Vec<u64> = needed
            .iter()
            .copied()
            .filter(|n| !have.contains(n))
            .collect();
        if absent.is_empty() {
            Ok(())
        } else {
            Err(Stop::Usage(format!(
                "{variable} lacks {absent:?}, which the rule of its complement reads"
            )))
        }
    };
    if p.chose(COMPLEMENT_VERSIONS) {
        missing(A_THREADS_VAR, fields::A_THREADS, &[Q_A2_RULE_THREADS])?;
        missing(A1_SIZES_VAR, fields::A1_SIZES, &Q_A2_RULE_SIZES)?;
        missing(A1_BATCH_VAR, fields::A1_BATCHES, &[Q_A2_RULE_A1_BATCH])?;
        missing(A2_PAIRS_VAR, fields::A2_PAIRS, &[Q_A2_RULE_A2_PAIRS])?;
    }
    if p.chose(COMPLEMENT_RETURN) {
        missing(A5_TIMES_MS_VAR, fields::A5_TIMES_MS, &[Q_A3_BIS_AT_MS])?;
        // The way `nudge` is read at that instant: a nudge made after it would be judged on
        // readings it had no part in.
        if nudge > Q_A3_BIS_AT_MS {
            return Err(Stop::Usage(format!(
                "{A5_NUDGE_DELAY_MS_VAR} ({nudge}) is after the instant the rule of \
                 Q-A3 bis reads ({Q_A3_BIS_AT_MS} ms): the way nudge would be judged before its \
                 nudge"
            )));
        }
    }
    Ok(())
}

/// The parts that take a share of the samples per case ([`check_floors`]).
const SAMPLED_PARTS: &[&str] = &[
    fields::A1,
    fields::A2,
    fields::C,
    fields::D1,
    fields::D2,
    fields::F,
    fields::G,
];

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
            .any(|v| v.counting == counting && p.runs(v, fields::B))
    };
    // The least samples of a measure and of a trial; they hold too for the fresh processes of A5
    // and of the monotony of D1, each of which gives one sample.
    let least_samples = bench_runner::least_samples(trial);
    // Each of them gives one sample per case, or per process.
    for (variable, key, parts) in [
        (SAMPLES_VAR, "samples_total", SAMPLED_PARTS),
        (
            A5_PROCESSES_VAR,
            "a5_processes",
            &[fields::A5, fields::A6][..],
        ),
        (
            D1_MONOTONY_PROCESSES_VAR,
            "d1_monotony_processes",
            &[fields::D1][..],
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
    // Past 64 bits, more than any total: refused below, like every total too small.
    let runs_rounds = runs.saturating_mul(p.whole(fields::ROUNDS));
    for (variable, key, least, concerned) in [
        (
            SAMPLES_VAR,
            "samples_total",
            runs_rounds,
            runs_any(SAMPLED_PARTS),
        ),
        (
            A3_CYCLES_VAR,
            fields::A3_CYCLES,
            runs_rounds,
            runs_any(&[fields::A3, fields::A4]),
        ),
        (B_FRAMES_VAR, fields::B_FRAMES, runs_rounds, runs_b(false)),
        (
            B_COUNT_FRAMES_VAR,
            fields::B_COUNT_FRAMES,
            runs_rounds,
            runs_b(true),
        ),
        (
            A5_PROCESSES_VAR,
            "a5_processes",
            runs,
            runs_any(&[fields::A5, fields::A6]),
        ),
        (
            D1_MONOTONY_PROCESSES_VAR,
            "d1_monotony_processes",
            runs,
            runs_any(&[fields::D1]),
        ),
        (
            D1_MONOTONY_CALLS_VAR,
            fields::D1_MONOTONY_CALLS,
            p.whole("d1_monotony_processes")
                .saturating_mul(p.whole(fields::D1_MONOTONY_THREADS)),
            runs_any(&[fields::D1]),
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

/// Whether `name` begins with `prefix`, whatever the case of either.
fn starts_ignoring_case(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Whether the variable `n` would change a build of the bench: a build of Rust, of the C of the
/// allocators, or the allocators' own behaviour.
fn changes_the_allocators_build(n: &str) -> bool {
    bench_runner::changes_a_build(n)
        || bench_runner::C_BUILD_VARIABLES.contains(&n)
        || ALLOCATOR_CHANGING_VARIABLES.contains(&n)
        || ALLOCATOR_CHANGING_PREFIXES.iter().any(|p| n.starts_with(p))
        || starts_ignoring_case(n, MIMALLOC_PREFIX)
}

/// Whether the variable `n` situates a build of the bench without changing it: recorded.
fn situates_the_allocators_build(n: &str) -> bool {
    bench_runner::situates_a_build(n) || bench_runner::JOB_SHARING_VARIABLES.contains(&n)
}

/// The arguments of the build of `variant` at `cpu`, for the host read, run in the folder of
/// the loads.
fn build_args(variant: &Variant, cpu: &CpuLevel) -> Vec<String> {
    let mut args =
        KERNELS_BUILD.variant_build_args(cpu, variant.name, &PINNED_RELEASE, variant.feature);
    args.extend([
        "--config".to_owned(),
        format!(
            "build.build-dir=\"{}\"",
            bench_runner::back_to_root(KERNELS, &format!("{BUILD_FOLDER}/{SHARED_BUILD}"))
        ),
    ]);
    args
}

fn program(root: &Path, variant: &Variant) -> PathBuf {
    KERNELS_BUILD.variant_path(root, variant.name)
}

/// Whether the build of `variant` is the one asked for, from what it says (`--describe`), or
/// why not: at the level `cpu`, its extensions on exactly as the compiler sets them there, no
/// debug assertions (`CpuLevel::check_release_with`, DEC-148); its allocator; then the
/// major version of mimalloc it runs, none for an allocator other than mimalloc.
fn built_as_asked(cpu: &CpuLevel, variant: &Variant, compiled: &Value) -> Result<(), String> {
    cpu.check_release_with(compiled, &json!({ fields::ALLOCATOR: variant.name }))?;
    let major = compiled[fields::MIMALLOC_VERSION]
        .as_u64()
        .map(|v| v / 10_000);
    if major != variant.mimalloc_major.map(u64::from) {
        let said = |major: Option<u64>| {
            major.map_or_else(|| "no mimalloc".to_owned(), |m| format!("mimalloc {m}"))
        };
        return Err(format!(
            "it runs {}, not {}",
            said(major),
            said(variant.mimalloc_major.map(u64::from))
        ));
    }
    Ok(())
}

/// Whether the cache line of the machine, as a build reads it (`--describe`), fits in the
/// alignment that build gives what each thread of B and G writes; or why not (unread, or wider).
fn lines_hold(compiled: &Value) -> Result<(), String> {
    let machine = compiled[fields::MACHINE_CACHE_LINE_BYTES].as_u64();
    let own = compiled[fields::OWN_LINE_BYTES].as_u64();
    match (machine, own) {
        (Some(line), Some(own)) if line <= own => Ok(()),
        (Some(line), Some(own)) => Err(format!(
            "the cache line of this machine is {line} bytes, wider than the {own} B and G align \
             what each thread writes to: their threads would share lines"
        )),
        (None, _) => Err(format!(
            "the cache line of this machine could not be read: {}",
            compiled[fields::MACHINE_CACHE_LINE_ERROR]
                .as_str()
                .unwrap_or("the build wrote no reading")
        )),
        (Some(_), None) => Err(format!(
            "the build gives no alignment for B and G ({})",
            compiled[fields::OWN_LINE_BYTES]
        )),
    }
}

/// The sizes the loads allocate (A1, A2, A3, A4, A5), from the settings: `--describe` allocates
/// one block of each before it reads the malloc zones of the process.
fn described_sizes(p: &Params) -> String {
    let mut sizes: Vec<u64> = [fields::A1_SIZES, fields::A3_ALTERNATE, fields::A3_TARGETS]
        .iter()
        .filter_map(|key| p.values.get(*key).and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_u64)
        .chain([p.whole(fields::A5_BLOCK_BYTES)])
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    bench_runner::joined(&sizes, bench_runner::LIST_SEPARATOR)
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
    /// Whether its process is given the purge delay of mimalloc at zero ([`PURGE_DELAY_VARIABLE`]):
    /// the launches of the mode `purge-zero` of complement 2, and they alone.
    purge_delay_zero: bool,
}

impl Launch {
    /// The options of mimalloc its process must receive, and see: the purge delay at zero for
    /// the mode `purge-zero`, nothing otherwise. The one source of what the bench gives
    /// (`Command::envs`) and of what it checks the process saw
    /// ([`Launch::allocator_environment`]).
    fn allocator_options(&self) -> &'static [(&'static str, &'static str)] {
        if self.purge_delay_zero {
            &[(PURGE_DELAY_VARIABLE, PURGE_DELAY_ZERO)]
        } else {
            &[]
        }
    }
    /// [`Launch::allocator_options`] as the loads write what their process saw.
    fn allocator_environment(&self) -> Value {
        Value::Object(
            self.allocator_options()
                .iter()
                .map(|&(variable, value)| (variable.to_owned(), json!(value)))
                .collect(),
        )
    }
}

/// The launches of pass `run`, in the order drawn for it from the seed: those of the first
/// measure, or of the complements chosen.
fn plan_launches(p: &Params, run: u64) -> Vec<Launch> {
    let mut out = if p.complements() {
        plan_complements(p, run)
    } else {
        plan_first_measure(p, run)
    };
    SplitMix64::new(p.whole(fields::SEED) ^ run.wrapping_mul(PASS_MIX)).shuffle(&mut out);
    out
}

/// The launches of the complements in pass `run`, before their order is drawn. Complement 1:
/// in each of its builds, A1 and A2 in one launch (`allocators`), and A5 in its modes `idle`
/// and `active`. Complement 2, in its build: A3 and A4 in two launches the same but for the
/// purge delay (`a3-a4`, the default; `a3-a4-purge-zero`, at zero), and A5 in its modes
/// `purge-zero` (at zero) and `nudge`. The parts of each launch come from those of its
/// complement ([`VERSIONS_PARTS`], [`RETURN_PARTS`]), the one source of the settings too.
fn plan_complements(p: &Params, run: u64) -> Vec<Launch> {
    let runs = p.whole("runs");
    // The parts of a complement but A5, which runs in fresh processes of its own.
    let loads = |parts: &[&'static str]| -> Vec<&'static str> {
        parts.iter().copied().filter(|&x| x != fields::A5).collect()
    };
    let mut out = Vec::new();
    for &variant in &p.variants {
        let launch = |label: String, parts: Vec<&'static str>, fresh, zero| Launch {
            variant,
            label: format!("{}-run{run}-{label}", variant.name),
            parts,
            mode: A5_MODES[0],
            set: SET_ALLOCATORS,
            fresh,
            monotony_process: 0,
            purge_delay_zero: zero,
        };
        if p.versions_in(variant) {
            out.push(launch(
                "allocators".into(),
                loads(&VERSIONS_PARTS),
                false,
                false,
            ));
        }
        if p.return_in(variant) {
            out.push(launch("a3-a4".into(), loads(&RETURN_PARTS), false, false));
            out.push(launch(
                "a3-a4-purge-zero".into(),
                loads(&RETURN_PARTS),
                false,
                true,
            ));
        }
        let modes = p.modes_of(variant);
        for i in 0..bench_runner::share_of_run(p.whole("a5_processes"), runs, run) {
            for &mode in &modes {
                let mut l = launch(
                    format!("a5-{mode}-{i}"),
                    vec![fields::A5],
                    true,
                    mode == fields::PURGE_ZERO,
                );
                l.mode = mode;
                out.push(l);
            }
        }
    }
    out
}

/// The launches of the first measure in pass `run`, before their order is drawn.
fn plan_first_measure(p: &Params, run: u64) -> Vec<Launch> {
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
            purge_delay_zero: false,
        };
        if !variant.counting {
            let parts = picked(variant, &ALLOCATOR_LOADS);
            if !parts.is_empty() {
                out.push(launch("allocators".into(), parts, SET_ALLOCATORS, false));
            }
        }
        if variant.counting_a1 && p.runs(variant, fields::A1) {
            out.push(launch(
                "counting-a1".into(),
                vec![fields::A1],
                SET_COUNTING,
                false,
            ));
        }
        let others = picked(variant, &OTHER_PARTS);
        if !others.is_empty() {
            out.push(launch(fields::PARTS.into(), others, SET_ALLOCATORS, false));
        }
        if p.runs(variant, fields::D1) {
            let total = p.whole("d1_monotony_processes");
            let first: u64 = (0..run)
                .map(|r| bench_runner::share_of_run(total, runs, r))
                .sum();
            for i in 0..bench_runner::share_of_run(total, runs, run) {
                let mut l = launch(
                    format!("d1-monotony-{i}"),
                    vec![fields::D1_MONOTONY],
                    SET_ALLOCATORS,
                    true,
                );
                l.monotony_process = first + i;
                out.push(l);
            }
        }
        if variant.parts.contains(&fields::A5) && (p.has(fields::A5) || p.has(fields::A6)) {
            for i in 0..bench_runner::share_of_run(p.whole("a5_processes"), runs, run) {
                if p.has(fields::A5) {
                    for &mode in &p.a5_modes {
                        let mut l = launch(
                            format!("a5-{mode}-{i}"),
                            vec![fields::A5],
                            SET_ALLOCATORS,
                            true,
                        );
                        l.mode = mode;
                        out.push(l);
                    }
                } else {
                    out.push(launch(
                        format!("a6-{i}"),
                        vec![fields::A6],
                        SET_ALLOCATORS,
                        true,
                    ));
                }
            }
        } else if p.runs(variant, fields::A6) {
            // A build without A5 (`count-cap`): A6 alone, in fresh processes.
            for i in 0..bench_runner::share_of_run(p.whole("a5_processes"), runs, run) {
                out.push(launch(
                    format!("a6-{i}"),
                    vec![fields::A6],
                    SET_ALLOCATORS,
                    true,
                ));
            }
        }
    }
    out
}

/// The parameters of `launch` in run `run`: the settings, the parts, and the share of this
/// launch of what is counted over all runs.
fn launch_params(p: &Params, launch: &Launch, run: u64) -> Value {
    let runs = p.whole("runs");
    let mut values = p.values.clone();
    let share = |key: &str| bench_runner::share_of_run(p.whole(key), runs, run);
    values.insert(fields::ALLOCATOR.into(), json!(launch.variant.name));
    values.insert(fields::PARTS.into(), json!(launch.parts));
    values.insert(fields::SAMPLES.into(), json!(share("samples_total")));
    for key in [fields::A3_CYCLES, fields::B_FRAMES, fields::B_COUNT_FRAMES] {
        values.insert(key.into(), json!(share(key)));
    }
    values.insert(
        fields::D1_MONOTONY_CALLS.into(),
        json!(bench_runner::share_of_run(
            p.whole(fields::D1_MONOTONY_CALLS),
            p.whole("d1_monotony_processes"),
            launch.monotony_process
        )),
    );
    let threads = if launch.set == SET_COUNTING {
        "counting_threads"
    } else {
        fields::A_THREADS
    };
    values.insert(fields::A_THREADS.into(), values[threads].clone());
    values.insert(fields::A_SET.into(), json!(launch.set));
    values.insert(fields::A5_MODE.into(), json!(launch.mode));
    values.insert(
        fields::PURGE_DELAY_ZERO.into(),
        json!(launch.purge_delay_zero),
    );
    // The loads write Q-A4's share per process, null below it.
    values.insert(fields::Q_A4_MOOT_SHARE.into(), json!(Q_A4_MOOT_SHARE));
    values.insert(
        fields::ORDER_SEED.into(),
        json!(p.whole(fields::SEED).wrapping_add(run)),
    );
    Value::Object(values)
}

impl Bench for PrepMemoire {
    bench_runner::bench_identity! {
        programs: &[KERNELS_PROGRAM],
    }

    fn default_output(&self) -> &'static str {
        // Asked after the settings are read: the complements write a result of their own.
        self.params
            .as_ref()
            .map_or(&FIRST_OUTPUT, Params::output)
            .get()
    }

    fn full_output(&self) -> &'static str {
        self.params
            .as_ref()
            .map_or(&FIRST_OUTPUT, Params::output)
            .published()
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let p = read_params(&setting_text, trial)?;
        p.output().name(&p.variant_parts());
        let recorded = bench_runner::build_environment_or_stop(
            changes_the_allocators_build,
            situates_the_allocators_build,
            "the builds or the allocators the bench measures",
        )?;
        let mut written = p.values.clone();
        written.insert(
            "variants".into(),
            json!(p.variants.iter().map(|v| v.name).collect::<Vec<_>>()),
        );
        written.insert(fields::PARTS.into(), json!(p.parts));
        written.insert("a5_modes".into(), json!(p.a5_modes));
        written.insert(
            "a5_modes_by_build".into(),
            p.variants
                .iter()
                .filter(|v| v.parts.contains(&fields::A5) && p.has(fields::A5))
                .map(|v| (v.name.to_owned(), json!(p.modes_of(v))))
                .collect::<Map<String, Value>>()
                .into(),
        );
        written.insert("complements".into(), json!(p.complements));
        // The file of a measure without `--output`: a trial, or `--output`, writes elsewhere.
        written.insert("default_output".into(), json!(p.output().get()));
        written.insert("cpu".into(), json!(bench_runner::PREPARATORY_CPU_LEVEL));
        written.insert("build_environment".into(), Value::Object(recorded));
        self.params = Some(p);
        Ok(Value::Object(written))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let kernels = root.join(KERNELS);
        let wanted = [
            "mimalloc",
            "libmimalloc-sys",
            "snmalloc-rs",
            "snmalloc-sys",
            "tikv-jemallocator",
            "tikv-jemalloc-sys",
            fields::BUMPALO,
            fields::BUMPALO_HERD,
            fields::BUMP_SCOPE,
            fields::BLINK_ALLOC,
            fields::SLOTMAP,
            fields::SLAB,
            fields::THUNDERDOME,
            fields::QUANTA,
            fields::SYSCTL,
            fields::CAP,
            fields::STATS_ALLOC,
            fields::ALLOCATION_COUNTER,
            "hashbrown",
            "foldhash",
            "rustc-hash",
            "crossbeam-queue",
            "rtrb",
            "libproc",
            "memory-stats",
            "serde_json",
        ];
        self.versions = json!(bench_runner::recorded_versions_with(
            &kernels,
            &["--all-features"],
            &wanted
        )?);
        // The level of the builds, read by the compiler on this machine, never assumed (its
        // `rustc -vV` is the toolchain's).
        let cpu = named_level(&kernels, bench_runner::PREPARATORY_CPU_LEVEL)?;
        let mut toolchain = cpu.toolchain()?;
        let version =
            |program: &str| text_in(&kernels, program, &["--version"]).unwrap_or_else(|e| e);
        toolchain["cc"] = json!(version("cc"));
        // snmalloc is C++.
        toolchain["c++"] = json!(version("c++"));
        toolchain["cmake"] = json!(version("cmake"));
        self.toolchain = toolchain;

        let p = self.params()?;
        let variants = p.variants.clone();
        let sizes = described_sizes(p);
        let sysctl = p
            .values
            .get(fields::D2_SYSCTL_NAME)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let reads_pressure = p.has(fields::D2);
        // The builds whose launches run B or G, which align what each thread writes.
        let aligned: Vec<&str> = variants
            .iter()
            .filter(|v| p.runs(v, fields::B) || p.runs(v, fields::G))
            .map(|v| v.name)
            .collect();
        for variant in variants {
            bench_runner::say!("building {}", variant.name);
            let built = CheckedBuild {
                folder: &kernels,
                from_root: Some(KERNELS),
                args: &build_args(variant, &cpu),
                log: &context.raw.join(format!("build-{}.log", variant.name)),
                what: &cpu.build_named(&format!("the build of {}", variant.name)),
                program: &program(root, variant),
                describe: &[
                    bench_runner::DESCRIBE_OPTION,
                    fields::SIZES_OPTION,
                    &sizes,
                    fields::SYSCTL_OPTION,
                    &sysctl,
                ],
            }
            .run(&|compiled| built_as_asked(&cpu, variant, compiled))?;
            self.replays.keep(variant.name, built.replay);
            let compiled = built.compiled;
            // The bench gives no option of mimalloc to `--describe`, and refuses its caller's.
            if compiled[fields::ALLOCATOR_ENVIRONMENT] != json!({}) {
                return Err(Stop::Failed(format!(
                    "the build {} saw options of mimalloc it was not given: {}",
                    variant.name,
                    compiled[fields::ALLOCATOR_ENVIRONMENT]
                )));
            }
            // A pressure reading that fails would stop D2 after the other parts: refused here.
            if reads_pressure
                && variant.parts.contains(&fields::D2)
                && compiled[fields::PRESSURE_READING][fields::VALUE].is_null()
            {
                return Err(Stop::Usage(format!(
                    "{D2_SYSCTL_NAME_VAR}: the build {} cannot read it: {}",
                    variant.name,
                    compiled[fields::PRESSURE_READING]
                )));
            }
            // A cache line wider than the alignment of B and G would make their threads share
            // lines: refused here, before any measure (the loads refuse it too, as a second net).
            if aligned.contains(&variant.name) {
                lines_hold(&compiled)
                    .map_err(|why| Stop::Usage(format!("the build {}: {why}", variant.name)))?;
            }
            self.described.insert(variant.name.to_owned(), compiled);
        }
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let p = self.params()?;
        let runs = p.whole("runs");
        let pause = Duration::from_millis(p.whole("launch_pause_ms"));
        // Each launch that ran: its build, label, output, and the options of mimalloc its
        // process was given.
        let mut outputs: Vec<(&'static Variant, String, PathBuf, Value)> = Vec::new();
        let mut given_purge_delay_zero: Vec<String> = Vec::new();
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
                    .map_err(bench_runner::failed_on(&params_path))?;
                if !(launch.fresh && after_fresh) {
                    std::thread::sleep(pause);
                }
                after_fresh = launch.fresh;
                bench_runner::say!("launch {label}");
                let mut command = Command::new(program(&context.root, launch.variant));
                command
                    .arg(bench_runner::PARAMS)
                    .arg(&params_path)
                    .arg(bench_runner::OUTPUT_OPTION)
                    .arg(&output);
                // To this process alone: never to the command, a build or another launch.
                command.envs(launch.allocator_options().iter().copied());
                if launch.purge_delay_zero {
                    given_purge_delay_zero.push(label.clone());
                }
                let status = command.status();
                let given = launch.allocator_environment();
                let entry = json!({
                    "launch": label,
                    "variant": launch.variant.name,
                    "run": run,
                    fields::PARTS: launch.parts,
                    "allocator_environment_given": given,
                    "conditions_after": context.machine.conditions(),
                });
                let why = match status {
                    Ok(status) if status.success() => {
                        runs_log.push(entry);
                        outputs.push((launch.variant, label.clone(), output, given));
                        continue;
                    }
                    Ok(status) => status.to_string(),
                    Err(e) => e.to_string(),
                };
                // Written down; the other launches go on, and the result says what is missing.
                bench_runner::say!("the launch {label} failed ({why}); going on");
                failed.push(json!({ "launch": entry, "why": why, fields::PARAMS: params_path }));
            }
        }
        let mut merged: BTreeMap<(String, String), Merged> = BTreeMap::new();
        for (variant, label, output, given) in &outputs {
            let read = bench_runner::read_json(output);
            let result = match read {
                Ok(result) => result,
                Err(why) => {
                    failed.push(json!({ "launch": label, "why": format!("its output: {why}") }));
                    continue;
                }
            };
            // What the process saw of mimalloc's options must be what the bench gave it: the
            // delay at zero in the mode purge-zero, nothing anywhere else.
            if let Err(why) = environment_seen_as_given(&result, given) {
                failed.push(json!({ "launch": label, "why": why }));
                continue;
            }
            for case in result[fields::CASES].as_array().into_iter().flatten() {
                let id = case[fields::ID].as_str().unwrap_or("").to_owned();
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
        let (comparisons, unanswered) = compare(&cases, &pairings_of(p));
        let readings = readings(&cases, readings_of(p));
        let reusable = reusable_rule(&cases, p);
        let summaries: Vec<Value> = cases.iter().map(|c| c.summary()).collect();
        let mut rules = Map::new();
        if p.chose(COMPLEMENT_VERSIONS) {
            rules.insert(
                "q_a2_combination".into(),
                q_a2_combination(&comparisons, &cases, p),
            );
        }
        if p.chose(COMPLEMENT_RETURN) {
            rules.insert("q_a3_bis".into(), q_a3_bis(&comparisons, &cases, p));
        }
        let exception = (!given_purge_delay_zero.is_empty()).then(|| {
            json!({
                "variable": PURGE_DELAY_VARIABLE,
                fields::VALUE: PURGE_DELAY_ZERO,
                "given_to": "the process of each launch of the mode purge-zero, by Command::env, and to no other: not to the command, nor to a build, nor to another launch; every MIMALLOC_* of the caller is still refused",
                "why": "complement 2 (DEC-129): the purge delay at zero, laid when the process starts, as the engine's launcher would; mimalloc reads its options as it loads",
                "checked": "each launch's output says which MIMALLOC_* its process saw; a launch that saw other than what it was given failed",
                "launches": given_purge_delay_zero,
            })
        });
        let result = json!({
            "plan": if p.complements() { "complements" } else { "first measure" },
            "complements": p.complements,
            "environment_set_by_the_bench": exception,
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "builds": p.variants.iter().map(|v| Ok(json!({
                "variant": v.name,
                "feature": v.feature,
                fields::PARTS: v.parts,
                "build": self.replays.line(v.name)?,
                "described": self.described.get(v.name),
            }))).collect::<Result<Vec<_>, Stop>>()?,
            "noise_rule": noise_rule(),
            "raw_samples": "every sample of every launch is in the raw folder of the run (bench/resultats/brut/prep-memoire/<date>/), one JSON per launch; this result holds their statistics",
            "launches": runs_log,
            "failed_launches": failed,
            "comparisons": comparisons,
            "unanswered_comparisons": unanswered,
            "readings": readings,
            "q_a4": reusable,
            "rules_of_the_complements": rules,
            fields::CASES: summaries,
        });
        if context.trial || failed.is_empty() {
            return Ok(result);
        }
        // A measure with a launch missing is not a result: what merged is kept beside the raw
        // outputs, and the run fails (its result then says only why).
        let partial = context.raw.join(PARTIAL_RESULT);
        bench_runner::write_hidden_json(&partial, &result).map_err(Stop::Failed)?;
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
            id: case[fields::ID].as_str().unwrap_or("").to_owned(),
            part: case[fields::PART].as_str().unwrap_or("").to_owned(),
            candidate: case[fields::CANDIDATE].as_str().unwrap_or("").to_owned(),
            params: case[fields::PARAMS].clone(),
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
        let metrics = case[fields::METRICS]
            .as_object()
            .ok_or_else(|| format!("{}: a launch has no metrics", self.id))?;
        for (name, metric) in metrics {
            self.units.insert(
                name.clone(),
                metric[fields::UNIT].as_str().unwrap_or("").to_owned(),
            );
            if let Some(r) = metric[fields::RESOLUTION].as_f64() {
                let kept = self.resolutions.entry(name.clone()).or_insert(r);
                *kept = kept.max(r);
            }
            if let Some(list) = metric[fields::SAMPLES].as_array() {
                if list.is_empty() {
                    return Err(format!("{}: {name} has no sample in a launch", self.id));
                }
                // A reading that failed is written `null`: kept apart, never a zero.
                self.samples
                    .entry(name.clone())
                    .or_default()
                    .extend(list.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)));
            } else if let Some(buckets) = metric[fields::HISTOGRAM].as_array() {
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
        if let Some(info) = case[fields::INFO].as_array() {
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
            m[fields::UNIT] = json!(self.units.get(name));
            m[fields::RESOLUTION] = json!(self.resolutions.get(name));
            m["source"] = json!(if self.samples.contains_key(name) {
                fields::SAMPLES
            } else {
                fields::HISTOGRAM
            });
            metrics.insert(name.clone(), m);
        }
        json!({
            "variant": self.variant,
            fields::ID: self.id,
            fields::PART: self.part,
            fields::CANDIDATE: self.candidate,
            fields::PARAMS: self.params,
            fields::METRICS: metrics,
            fields::INFO: self.info,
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
        let (q1, median, q3) = bench_runner::quartiles(&sorted);
        Some(Self {
            median,
            q1,
            q3,
            p99: quantile(&sorted, bench_runner::P99),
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
            median: at(bench_runner::MEDIAN),
            q1: at(bench_runner::LOWER_QUARTILE),
            q3: at(bench_runner::UPPER_QUARTILE),
            p99: at(bench_runner::P99),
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
            fields::COUNT: self.count,
            "failed_readings": self.failed,
        })
    }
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
const ALLOCATORS: (&str, Pin) = (fields::SET, Pin::Text(SET_ALLOCATORS));
/// A1 at the counting threads, in the launch the counters and their allocators run alike.
const COUNTING: (&str, Pin) = (fields::SET, Pin::Text(SET_COUNTING));
/// The thread count the demand reads for Q-A1 and Q-A2.
const AT_8: (&str, Pin) = (fields::THREADS, Pin::Whole(8));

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

/// The time metric of A1 (per allocation and its release) and A2 (per block received and
/// freed), as the loads name it.
const A_TIME: &[&str] = &[fields::NS_PER_PAIR];
const A_CYCLE: &[&str] = &[fields::US_PER_CYCLE];
const B_TIME: &[&str] = &[
    fields::NS_PER_OBJECT,
    fields::SLICES_US_PER_FRAME,
    fields::RESET_US_PER_FRAME,
];
const C_OPS: &[&str] = &[
    "get_valid_random_ns_per_op",
    "iterate_live_ns_per_op",
    "insert_ns_per_op",
    "remove_half_random_ns_per_op",
    "get_stale_free_slot_ns_per_op",
    "reinsert_half_ns_per_op",
    "get_stale_reused_slot_ns_per_op",
    fields::WORST_GROWING_INSERT_US,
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
        fields::A1,
        (fields::SYSTEM, fields::SYSTEM),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A1",
        fields::A2,
        (fields::SYSTEM, fields::SYSTEM),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A1",
        fields::A3,
        (fields::SYSTEM, fields::SYSTEM),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_CYCLE,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A1 (information)",
        fields::A4,
        (fields::SYSTEM, fields::SYSTEM),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_CYCLE,
        &[ALLOCATORS, AT_8],
    ),
    // Q-A2: mimalloc 2 against mimalloc 3, at 8 threads.
    pairing(
        "Q-A2",
        fields::A1,
        (fields::MIMALLOC2, fields::MIMALLOC2),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A2",
        fields::A2,
        (fields::MIMALLOC2, fields::MIMALLOC2),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS, AT_8],
    ),
    pairing(
        "Q-A2 (information)",
        fields::A3,
        (fields::MIMALLOC2, fields::MIMALLOC2),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_CYCLE,
        &[ALLOCATORS, AT_8],
    ),
    // The references, against mimalloc 3, at every thread count: information.
    pairing(
        "A, references",
        fields::A1,
        (fields::SNMALLOC, fields::SNMALLOC),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        fields::A2,
        (fields::SNMALLOC, fields::SNMALLOC),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        fields::A3,
        (fields::SNMALLOC, fields::SNMALLOC),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_CYCLE,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        fields::A1,
        (fields::JEMALLOC, fields::JEMALLOC),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        fields::A2,
        (fields::JEMALLOC, fields::JEMALLOC),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        "A, references",
        fields::A3,
        (fields::JEMALLOC, fields::JEMALLOC),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_CYCLE,
        &[ALLOCATORS],
    ),
    // Q-B1 to Q-B3: every arena and witness against bumpalo.
    pairing(
        "Q-B1",
        fields::B,
        (fields::MIMALLOC3, fields::BUMP_SCOPE),
        (fields::MIMALLOC3, fields::BUMPALO),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B1, Q-B2",
        fields::B,
        (fields::MIMALLOC3, fields::BUMPALO_HERD),
        (fields::MIMALLOC3, fields::BUMPALO),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B1, Q-B2",
        fields::B,
        (fields::MIMALLOC3, fields::BUMP_SCOPE_POOL),
        (fields::MIMALLOC3, fields::BUMPALO),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B1, Q-B2",
        fields::B,
        (fields::MIMALLOC3, fields::BLINK_ALLOC),
        (fields::MIMALLOC3, fields::BUMPALO),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B3",
        fields::B,
        (fields::MIMALLOC3, fields::KEPT_CAPACITY),
        (fields::MIMALLOC3, fields::BUMPALO),
        B_TIME,
        &[],
    ),
    pairing(
        "Q-B (heap witness)",
        fields::B,
        (fields::MIMALLOC3, fields::HEAP_BOX),
        (fields::MIMALLOC3, fields::BUMPALO),
        B_TIME,
        &[],
    ),
    // Q-C1: the flat witness against slotmap; Q-C2: the blocks against the flat witness.
    pairing(
        "Q-C1",
        fields::C,
        (fields::MIMALLOC3, fields::WITNESS_FLAT),
        (fields::MIMALLOC3, fields::SLOTMAP),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C1",
        fields::C,
        (fields::MIMALLOC3, fields::WITNESS_FLAT),
        (fields::MIMALLOC3, fields::SLOTMAP_DENSE),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C (speed reference)",
        fields::C,
        (fields::MIMALLOC3, fields::WITNESS_FLAT),
        (fields::MIMALLOC3, fields::SLAB),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C (information)",
        fields::C,
        (fields::MIMALLOC3, fields::WITNESS_FLAT),
        (fields::MIMALLOC3, fields::THUNDERDOME),
        C_OPS,
        &[],
    ),
    pairing(
        "Q-C2",
        fields::C,
        (fields::MIMALLOC3, fields::WITNESS_BLOCKS),
        (fields::MIMALLOC3, fields::WITNESS_FLAT),
        C_OPS,
        &[],
    ),
    // Q-D1: quanta against std.
    pairing(
        "Q-D1",
        fields::D1,
        (fields::MIMALLOC3, fields::QUANTA),
        (fields::MIMALLOC3, fields::STD),
        &[fields::NS_PER_CALL],
        &[],
    ),
    // Q-E: the cost of each counter, against the allocator it wraps.
    pairing(
        "Q-E1",
        fields::A1,
        (fields::COUNT_CAP, fields::COUNT_CAP),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[COUNTING],
    ),
    pairing(
        "Q-E1",
        fields::A1,
        (fields::COUNT_STATS_ALLOC, fields::COUNT_STATS_ALLOC),
        (fields::SYSTEM, fields::SYSTEM),
        A_TIME,
        &[COUNTING],
    ),
    pairing(
        "Q-E2",
        fields::A1,
        (
            fields::COUNT_ALLOCATION_COUNTER,
            fields::COUNT_ALLOCATION_COUNTER,
        ),
        (fields::SYSTEM, fields::SYSTEM),
        A_TIME,
        &[COUNTING],
    ),
    // Q-F1: the three tables two by two.
    pairing(
        "Q-F1",
        fields::F,
        (fields::MIMALLOC3, fields::HASHBROWN_FOLDHASH),
        (fields::MIMALLOC3, fields::STD_SIPHASH),
        F_OPS,
        &[],
    ),
    pairing(
        "Q-F1",
        fields::F,
        (fields::MIMALLOC3, fields::HASHBROWN_FOLDHASH),
        (fields::MIMALLOC3, fields::HASHBROWN_RUSTC_HASH),
        F_OPS,
        &[],
    ),
    pairing(
        "Q-F1",
        fields::F,
        (fields::MIMALLOC3, fields::HASHBROWN_RUSTC_HASH),
        (fields::MIMALLOC3, fields::STD_SIPHASH),
        F_OPS,
        &[],
    ),
    // Q-G1: the shared queue against one ring per writer, per write made (the packets of a
    // window that refused no write: a refusal of a full ring costs less than a write; a write
    // over the oldest record of the full queue is made, and stays)...
    pairing(
        Q_G1,
        fields::G,
        (fields::MIMALLOC3, fields::CROSSBEAM_SHARED_QUEUE),
        (fields::MIMALLOC3, fields::RTRB_RING_PER_WRITER),
        &[Q_G1_METRIC],
        &[],
    ),
    // ...and, for information, per write of every packet, refusals included.
    pairing(
        "Q-G1 (information: every packet, refused writes included)",
        fields::G,
        (fields::MIMALLOC3, fields::CROSSBEAM_SHARED_QUEUE),
        (fields::MIMALLOC3, fields::RTRB_RING_PER_WRITER),
        &[fields::WRITE_NS],
        &[],
    ),
];

/// Q-G1, and the metric its rule reads: per write made, never a refused one (`kernels/src/
/// part_g.rs`, `MADE_WRITE`). A new name: `accepted_write_ns` meant another metric in the
/// first measure.
const Q_G1: &str = "Q-G1";
const Q_G1_METRIC: &str = fields::MADE_WRITE_NS;

/// The question of complement 1's comparisons, and of complement 2's on A3 and A4.
const Q_A2_COMPLEMENT: &str = "Q-A2 (complement 1)";
const Q_A3_BIS_COMPLEMENT: &str = "Q-A3 bis (complement 2)";

/// Complement 1: mimalloc 2 against mimalloc 3, `a` first, at every size, batch, order and
/// thread count run (the rule reads its twelve cases among them, the others are published for
/// information).
const Q_A2_PAIRINGS: &[Pairing] = &[
    pairing(
        Q_A2_COMPLEMENT,
        fields::A1,
        (fields::MIMALLOC2, fields::MIMALLOC2),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS],
    ),
    pairing(
        Q_A2_COMPLEMENT,
        fields::A2,
        (fields::MIMALLOC2, fields::MIMALLOC2),
        (fields::MIMALLOC3, fields::MIMALLOC3),
        A_TIME,
        &[ALLOCATORS],
    ),
];

/// Complement 2: A3 and A4 of mimalloc 3 at its default purge delay (`a`) against the same at
/// zero (`b`), at every target and thread count: « a faster » is the delay at zero slower.
const Q_A3_BIS_PAIRINGS: &[Pairing] = &[
    pairing(
        Q_A3_BIS_COMPLEMENT,
        fields::A3,
        (RETURN_VARIANT, RETURN_VARIANT),
        (RETURN_VARIANT, PURGE_ZERO_CANDIDATE),
        A_CYCLE,
        &[ALLOCATORS],
    ),
    pairing(
        Q_A3_BIS_COMPLEMENT,
        fields::A4,
        (RETURN_VARIANT, RETURN_VARIANT),
        (RETURN_VARIANT, PURGE_ZERO_CANDIDATE),
        A_CYCLE,
        &[ALLOCATORS],
    ),
];

/// The comparisons this run reads: those of the first measure, or of the complements chosen.
fn pairings_of(p: &Params) -> Vec<&'static Pairing> {
    if !p.complements() {
        return PAIRINGS.iter().collect();
    }
    let mut out = Vec::new();
    if p.chose(COMPLEMENT_VERSIONS) {
        out.extend(Q_A2_PAIRINGS);
    }
    if p.chose(COMPLEMENT_RETURN) {
        out.extend(Q_A3_BIS_PAIRINGS);
    }
    out
}

/// What a question reads that is not a comparison of two medians: a part, its metrics (all
/// when empty), in every build that ran it.
type Reading = (&'static str, &'static str, &'static [&'static str]);

/// The readings of the complements: every reading of A5 (the nudge's among them), A6 from the
/// same processes, and the footprints of A3 and A4.
const COMPLEMENT_READINGS: &[Reading] = &[
    (
        "Q-A2 (complement 1, the condition on the memory), Q-A3 bis, Q-A4: memory given back after a release, by build and mode (A5); nudge_at_ms and nudge_us: the nudge of the mode nudge",
        fields::A5,
        &[],
    ),
    ("A6: start of a process", fields::A6, &[]),
    (A_FOOTPRINT_QUESTION, fields::A3, A_FOOTPRINT),
    (A_FOOTPRINT_QUESTION, fields::A4, A_FOOTPRINT),
];

/// The readings this run publishes.
fn readings_of(p: &Params) -> &'static [Reading] {
    if p.complements() {
        COMPLEMENT_READINGS
    } else {
        READINGS
    }
}

const READINGS: &[Reading] = &[
    (
        "Q-A1, Q-A3, Q-A4: memory given back after a release (A5)",
        fields::A5,
        &[],
    ),
    ("A6: start of a process", fields::A6, &[]),
    (
        "Q-B1: global allocations per frame once warm (counting builds)",
        fields::B,
        &[
            fields::GLOBAL_ALLOCATIONS_PER_FRAME,
            fields::GLOBAL_BYTES_PER_FRAME,
        ],
    ),
    (
        "Q-B2: taking and giving back a member of a shared arena, per frame",
        fields::B,
        &[fields::MEMBER_TAKE_AND_GIVE_BACK],
    ),
    (
        "Q-B: memory kept after the reset (live bytes: counting builds)",
        fields::B,
        &[
            fields::FOOTPRINT_KEPT_AFTER_RESET,
            fields::RESIDENT_KEPT_AFTER_RESET,
            fields::LIVE_BYTES_KEPT_AFTER_RESET,
        ],
    ),
    (
        "Q-C1, Q-C2: stale handles answered after reuse, growths, insertions that grew",
        fields::C,
        &[
            fields::STALE_HANDLES_ANSWERED,
            fields::GROWTHS_PER_FILL,
            fields::WORST_INSERT_US,
            fields::WORST_GROWING_INSERT_US,
            fields::GROWING_INSERT_NS,
        ],
    ),
    (
        "Q-D1: readings that went backwards, background threads",
        fields::D1_MONOTONY,
        &[],
    ),
    ("Q-D2: one reading of the memory pressure", fields::D2, &[]),
    (
        "Q-E1, Q-E2: whether each counter counts right",
        fields::E_EXACT,
        &[],
    ),
    (
        "Q-G1: one write timed alone (99th centile; under two steps of the clock is its floor), records lost, reader throughput",
        fields::G,
        &[
            fields::MADE_SINGLE_WRITE_NS,
            fields::REFUSED_SINGLE_WRITE_NS,
            fields::MADE_PACKET_SHARE,
            fields::LOST_SHARE,
            fields::READER_RECORDS_PER_S,
        ],
    ),
    (
        "Q-G1: cost of two clock readings around a write",
        fields::G_CLOCK,
        &[],
    ),
    (A_FOOTPRINT_QUESTION, fields::A3, A_FOOTPRINT),
    (A_FOOTPRINT_QUESTION, fields::A4, A_FOOTPRINT),
];

/// The footprints of A3 and A4, read the same way in both.
const A_FOOTPRINT_QUESTION: &str = "A3, A4: footprint at full over the reading before the first cycle; kept, over the reading before the round";
const A_FOOTPRINT: &[&str] = &[
    fields::FOOTPRINT_GROWTH_AT_FULL,
    fields::FOOTPRINT_KEPT_AFTER_MIB,
    fields::RESIDENT_KEPT_AFTER_MIB,
];

/// The readings of [`READINGS`]: for each case, the median, 99th centile, extremes, count and
/// failed readings of each metric (a metric whose readings all failed is kept, its count 0).
/// Their notes are with the case, in `cases`.
fn readings(cases: &[&Merged], asked: &[Reading]) -> Vec<Value> {
    asked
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
                                    fields::COUNT: s.count,
                                    "failed_readings": s.failed,
                                }),
                            )
                        })
                        .collect();
                    (!picked.is_empty()).then(|| {
                        json!({
                            "variant": c.variant,
                            fields::CANDIDATE: c.candidate,
                            fields::PARAMS: c.params,
                            fields::METRICS: picked,
                        })
                    })
                })
                .collect();
            json!({ "question": question, fields::PART: part, "rows": rows })
        })
        .collect()
}

/// The comparisons of [`PAIRINGS`], always between cases of the same parameters; and the
/// pairings that gave none (a build or a part not run, or a parameter the question reads, such
/// as 8 threads, not among the settings), so that a question left without an answer says so.
fn compare(cases: &[&Merged], pairings: &[&Pairing]) -> (Vec<Value>, Vec<Value>) {
    let mut out = Vec::new();
    let mut unanswered = Vec::new();
    for &pairing in pairings {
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
                fields::PART: pairing.part,
                "a": format!("{}:{}", pairing.a.0, pairing.a.1),
                "b": format!("{}:{}", pairing.b.0, pairing.b.1),
                "only": only,
                "why": "no case of a and b with the same parameters and these values: a build or a part not run, or a value missing from the settings",
            }));
        }
    }
    (out, unanswered)
}

/// Q-A4 as the demand states it (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, Q-A4), its
/// thresholds taken as given there: « reusable » stays if the rise of the memory macOS holds
/// reclaimable covers at least this share of G, what left the footprint while staying
/// resident...
const Q_A4_COVER_SHARE: f64 = 0.9;
/// ...and the rule is moot when G is under this share of the memory freed.
const Q_A4_MOOT_SHARE: f64 = 0.1;
/// The build and the mode of A5 the rule reads; the other mode is published for information.
const Q_A4_VARIANT: &str = fields::MIMALLOC3;
const Q_A4_MODE: &str = fields::ACTIVE;
/// Bytes in a mebibyte, the unit of the readings of memory.
const MIB: f64 = 1_048_576.0;

/// What the rule of Q-A4 says of one case of A5.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reusable {
    /// The rise of `Reclaimable` covers at least the cover share of G.
    Holds,
    /// It covers less: the question goes up to the maintainer.
    Fails,
    /// G is under the moot share of the memory freed: nothing reusable to judge.
    Moot,
    /// A reading is missing.
    NotApplied,
}

/// The bytes A5 would allocate for these settings: whole blocks only (`a5_bytes` cut down to a
/// multiple of `a5_block_bytes`). Only for the refusal of a setting that would allocate nothing,
/// before the lock; the rules read what the loads wrote they allocated ([`a5_freed_mib`]).
fn a5_allocated_bytes(values: &Map<String, Value>) -> u64 {
    let block = whole_in(values, fields::A5_BLOCK_BYTES).max(1);
    whole_in(values, fields::A5_BYTES) / block * block
}

/// The last instant of the readings of A5 (the one Q-A4 reads).
fn a5_last(p: &Params) -> u64 {
    p.wholes(fields::A5_TIMES_MS).last().copied().unwrap_or(0)
}

/// The memory a case of A5 freed, in MiB: what its processes wrote they allocated, in whole
/// blocks (`allocated_bytes` in their notes, `kernels/src/part_a.rs`); `None` when no process
/// wrote it, or when two wrote different figures.
fn a5_freed_mib(c: &Merged) -> Option<f64> {
    let mut written = c
        .info
        .iter()
        .filter_map(|note| note[fields::ALLOCATED_BYTES].as_u64());
    let first = written.next()?;
    written
        .all(|bytes| bytes == first)
        .then(|| first as f64 / MIB)
}

/// The rule of Q-A4 on one case of A5, at the instant `last`: per process, G, the rise of the
/// reclaimable memory and the share of G it covers; their statistics and the verdict on the
/// medians. `ruled`: whether the rule that reads the row decides by it (Q-A4: the mode `active`
/// only; Q-A3 bis: each of its ways).
fn reusable_row(c: &Merged, last: u64, ruled: bool) -> (Value, Reusable) {
    let freed = a5_freed_mib(c);
    let freed_mib = freed.unwrap_or(f64::NAN);
    let series = |name: &str| c.samples.get(name).map_or(&[][..], Vec::as_slice);
    // One value of each per process, in the order of the launches: they line up.
    let footprint = series(&format!("returned_mib_footprint_at_{last}ms"));
    let resident = series(&format!("returned_mib_resident_at_{last}ms"));
    let before = series("reclaimable_before_allocation_mib");
    let after = series(&format!("reclaimable_at_{last}ms_mib"));
    // Per process, as the loads wrote it: null when G is under the moot share.
    let covered = series(&fields::reclaimable_gain_share(last));
    let g: Vec<f64> = footprint.iter().zip(resident).map(|(f, r)| f - r).collect();
    let rise: Vec<f64> = after.iter().zip(before).map(|(a, b)| a - b).collect();
    let stats = |values: &[f64]| Stats::of_samples(values).unwrap_or_else(|| Stats::nothing(0));
    let (sg, srise, scovered) = (stats(&g), stats(&rise), stats(covered));
    let (verdict, kind) = if sg.count == 0 {
        (
            "not applied: no reading of G".to_owned(),
            Reusable::NotApplied,
        )
    } else if freed.is_none() {
        (
            "not applied: the processes wrote no memory allocated (allocated_bytes), or \
             different figures"
                .to_owned(),
            Reusable::NotApplied,
        )
    } else if sg.median < Q_A4_MOOT_SHARE * freed_mib {
        (
            format!(
                "moot: G is under {Q_A4_MOOT_SHARE} of the memory freed; what stayed in the \
                 footprint is Q-A3's"
            ),
            Reusable::Moot,
        )
    } else if scovered.count == 0 {
        (
            "not applied: the reclaimable memory could not be read".to_owned(),
            Reusable::NotApplied,
        )
    } else if scovered.median >= Q_A4_COVER_SHARE {
        ("reusable stays".to_owned(), Reusable::Holds)
    } else {
        (
            "the question goes up to the maintainer".to_owned(),
            Reusable::Fails,
        )
    };
    let mode = c.params[fields::MODE].as_str().unwrap_or("");
    let row = json!({
        fields::MODE: mode,
        "ruled": ruled,
        fields::PROCESSES: footprint.len(),
        "freed_mib": freed,
        "g_mib": sg.to_json(),
        "reclaimable_rise_mib": srise.to_json(),
        "covered_share_of_g": scovered.to_json(),
        "verdict": verdict,
    });
    (row, kind)
}

/// Q-A4 for each case of A5 of [`Q_A4_VARIANT`], at the last instant of the readings after the
/// release (`a5_times_ms`, 5 000 ms by default: the demand's 5 s). Per process: G = F − R, the
/// footprint given back less the resident size given back; the rise of the reclaimable memory
/// between the reading before the allocation and the one at that instant; the share of G it
/// covers. Their statistics, and the rule applied to the medians.
fn reusable_rule(cases: &[&Merged], p: &Params) -> Value {
    let last = a5_last(p);
    let rows: Vec<Value> = cases
        .iter()
        .filter(|c| c.variant == Q_A4_VARIANT && c.part == fields::A5)
        .map(|c| reusable_row(c, last, c.params[fields::MODE] == Q_A4_MODE).0)
        .collect();
    json!({
        "source": "the demand, docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, Q-A4; its thresholds as given there",
        "rule": "G = F - R (footprint given back less resident size given back, at the instant below); « reusable » stays if the rise of Reclaimable (/usr/bin/footprint, before the allocation to that instant) covers at least cover_share of G; otherwise the question goes up to the maintainer; moot if G is under moot_share of the memory freed. Read on the medians over the processes, mode active; idle for information",
        "cover_share": Q_A4_COVER_SHARE,
        "moot_share": Q_A4_MOOT_SHARE,
        "variant": Q_A4_VARIANT,
        "mode_ruled": Q_A4_MODE,
        "at_ms": last,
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

/// Whether the process of a launch saw, of mimalloc's options, what the bench gave it
/// (`given`): its output's `allocator_environment`, written by the loads.
fn environment_seen_as_given(output: &Value, given: &Value) -> Result<(), String> {
    let seen = &output[fields::ALLOCATOR_ENVIRONMENT];
    if seen == given {
        Ok(())
    } else {
        Err(format!(
            "its process saw {seen} of the options of mimalloc; the bench gave it {given}"
        ))
    }
}

/// The rule of Q-A2 on complement 1, written before the measure (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12, « Où une règle
/// ne s'applique pas proprement », and the demand's complement 1; DEC-129, read with DEC-130),
/// its cases as given there: at 8 threads, the eight cases of A1 of the question (these sizes,
/// both orders of release, batches of 1 000) and the four of A2 at four pairs (4→4)...
const Q_A2_RULE_THREADS: u64 = 8;
const Q_A2_RULE_SIZES: [u64; 4] = [16, 64, 256, 1024];
const Q_A2_RULE_A1_BATCH: u64 = 1000;
/// The orders of release of A1, as `FreeOrder::name` of `kernels/src/part_a.rs` names them (a
/// test reads that file).
const Q_A2_RULE_A1_ORDERS: [&str; 2] = [fields::REVERSE, fields::SAME];
const Q_A2_RULE_A2_PAIRS: u64 = 4;

/// One case of the rule of Q-A2: its comparison (mimalloc 2 as `a`, mimalloc 3 as `b`), the
/// ratio of the medians, time of version 2 over time of version 3, and the ratio the rule counts:
/// that one beyond the noise, 1 in the noise (or below the clock's resolution); `None` when it
/// cannot be read (a case beyond the noise whose median of version 3 is at or below its
/// resolution).
fn q_a2_case(c: &Value) -> (Value, Option<f64>, bool) {
    let verdict = c["verdict"].as_str().unwrap_or("");
    let beyond = matches!(verdict, "a faster" | "b faster");
    let (v2, v3) = (
        c["median_a"].as_f64().unwrap_or(f64::NAN),
        c["median_b"].as_f64().unwrap_or(f64::NAN),
    );
    let readable = v3 > c["resolution_b"].as_f64().unwrap_or(0.0) && v2.is_finite();
    let ratio = readable.then(|| v2 / v3);
    let counted = if beyond { ratio } else { Some(1.0) };
    let row = json!({
        fields::PART: c[fields::PART],
        fields::PARAMS: c[fields::PARAMS],
        "median_v2": v2,
        "median_v3": v3,
        "iqr_v2": c["iqr_a"],
        "iqr_v3": c["iqr_b"],
        "noise_threshold": c["noise_threshold"],
        "verdict": verdict,
        "ratio_v2_over_v3": ratio,
        "ratio_counted": counted,
    });
    (row, counted, beyond)
}

/// Whether the parameters of a comparison are one of the rule's twelve cases.
fn in_q_a2_rule(c: &Value) -> bool {
    let params = &c[fields::PARAMS];
    let at = |key: &str, n: u64| params[key].as_u64() == Some(n);
    if c["question"] != Q_A2_COMPLEMENT
        || c["metric"] != fields::NS_PER_PAIR
        || !at(fields::THREADS, Q_A2_RULE_THREADS)
        || !Q_A2_RULE_SIZES.iter().any(|&s| at(fields::BYTES, s))
    {
        return false;
    }
    // A1 runs both orders of release and no other: every order is one of the rule's.
    match c[fields::PART].as_str() {
        Some(fields::A1) => at(fields::BATCH, Q_A2_RULE_A1_BATCH),
        Some(fields::A2) => at(fields::PAIRS, Q_A2_RULE_A2_PAIRS),
        _ => false,
    }
}

/// Q-A2 on complement 1: the geometric mean of the twelve ratios the rule counts, and its
/// verdict — version 2 replaces version 3 if the mean is under 1 and version 2 does not give the
/// memory back more slowly (A5, [`memory_given_back_no_slower`]); exactly 1 (every case in the
/// noise), version 3 stays and is measured again; above, version 3 stays. Read only on a
/// measure whose machine was at rest (DEC-129).
fn q_a2_combination(comparisons: &[Value], cases: &[&Merged], p: &Params) -> Value {
    let rows: Vec<(Value, Option<f64>, bool)> = comparisons
        .iter()
        .filter(|c| in_q_a2_rule(c))
        .map(q_a2_case)
        .collect();
    let expected = Q_A2_RULE_SIZES.len() * (Q_A2_RULE_A1_ORDERS.len() + 1);
    let counted: Vec<f64> = rows.iter().filter_map(|(_, r, _)| *r).collect();
    let memory = memory_given_back_no_slower(cases, p);
    let (mean, verdict) = if rows.len() != expected {
        (
            None,
            format!(
                "not applied: {} of the {expected} cases of the rule were measured",
                rows.len()
            ),
        )
    } else if counted.len() != expected {
        (
            None,
            "not applied: a case beyond the noise has a median of version 3 at or below its \
             resolution: its ratio cannot be read"
                .to_owned(),
        )
    } else {
        let mean = (counted.iter().map(|r| r.ln()).sum::<f64>() / expected as f64).exp();
        let verdict = if rows.iter().all(|(_, _, beyond)| !beyond) {
            "version 3 stays, and is measured again: every case is in the noise (mean 1)".to_owned()
        } else if mean < 1.0 {
            match memory["holds"].as_bool() {
                Some(true) => "version 2 replaces version 3: faster beyond the noise on the mean, and it gives the memory back no slower (A5)".to_owned(),
                Some(false) => "version 3 stays: version 2 is faster on the mean, but gives the memory back more slowly (A5)".to_owned(),
                None => "version 2 would replace version 3 on the mean, but A5 of both was not read: the condition on the memory is open".to_owned(),
            }
        } else {
            "version 3 stays: the mean is not under 1".to_owned()
        };
        (Some(mean), verdict)
    };
    json!({
        "source": "the demand, docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, « Complément 1 »; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/ §12 (DEC-129, read with DEC-130)",
        "rule": "at 8 threads, for each of the eight cases of A1 of the question (16, 64, 256 and 1 024 bytes, both orders of release, batches of 1 000) and the four of A2 at four pairs: the ratio of the medians, time of version 2 over time of version 3, if beyond the noise (DEC-103), 1 if in the noise. Version 2 replaces version 3 as soon as the geometric mean of the twelve is under 1, if it does not give the memory back more slowly (A5); at 1 exactly (all in the noise), version 3 stays and is measured again; above 1, version 3 stays. The sizes count alike (a supposition: what the engine asks for is not known)",
        "read_only_if": "machine_at_rest is true in this result (DEC-129: the rule is read on the measure at rest only)",
        fields::THREADS: Q_A2_RULE_THREADS,
        fields::A1_SIZES: Q_A2_RULE_SIZES,
        "a1_batch": Q_A2_RULE_A1_BATCH,
        fields::A2_PAIRS: Q_A2_RULE_A2_PAIRS,
        fields::CASES: rows.into_iter().map(|(row, _, _)| row).collect::<Vec<_>>(),
        "geometric_mean": mean,
        "memory_condition": memory,
        "verdict": verdict,
        "information": "every other size, batch and thread count is in comparisons (question « Q-A2 (complement 1) »)",
    })
}

/// The case of A5 of `variant` in `mode`, if it ran.
fn a5_case<'a>(cases: &[&'a Merged], variant: &str, mode: &str) -> Option<&'a Merged> {
    cases
        .iter()
        .copied()
        .find(|c| c.variant == variant && c.part == fields::A5 && c.params[fields::MODE] == mode)
}

/// The condition of Q-A2 on the memory, as this bench reads it (written before the measure):
/// version 2 « gives the memory back more slowly » when, in a mode of A5 both builds ran, at an
/// instant of the readings, the share of the footprint version 3 gave back exceeds version 2's by
/// more than the noise (DEC-103: `noise_threshold`, `noise_iqrs()` times the larger interquartile
/// range of the two series of processes). It holds when no such instant is found; it is not read
/// when neither mode ran in both.
fn memory_given_back_no_slower(cases: &[&Merged], p: &Params) -> Value {
    let times = p.wholes(fields::A5_TIMES_MS);
    let mut rows = Vec::new();
    let mut slower = false;
    for mode in A5_MODES {
        let (Some(v3), Some(v2)) = (
            a5_case(cases, fields::MIMALLOC3, mode),
            a5_case(cases, fields::MIMALLOC2, mode),
        ) else {
            continue;
        };
        for &t in &times {
            let name = format!("returned_share_footprint_at_{t}ms");
            let (Some(s3), Some(s2)) = (v3.stats.get(&name), v2.stats.get(&name)) else {
                continue;
            };
            if s3.count == 0 || s2.count == 0 {
                continue;
            }
            let noise = noise_threshold(s3.iqr(), s2.iqr());
            // Shares of the footprint, not durations: no tick of the clock.
            let v2_slower =
                noise_gap((s3.median, s3.iqr()), (s2.median, s2.iqr()), None) == Gap::SecondLower;
            slower |= v2_slower;
            rows.push(json!({
                fields::MODE: mode,
                "metric": name,
                "median_v3": s3.median,
                "median_v2": s2.median,
                "iqr_v3": s3.iqr(),
                "iqr_v2": s2.iqr(),
                "noise_threshold": noise,
                "v2_gives_back_less_beyond_the_noise": v2_slower,
            }));
        }
    }
    json!({
        "reading": "version 2 gives the memory back more slowly if, in a mode of A5 both builds ran (idle, active), at an instant of the readings, the share of the footprint version 3 gave back exceeds version 2's beyond the noise (DEC-103)",
        "rows": rows,
        "holds": if rows.is_empty() { Value::Null } else { json!(!slower) },
    })
}

/// The rule of Q-A3 bis, as the demand writes it (« Complément 2 », DEC-129), its thresholds
/// taken as given there: a way suits if it gives back at least this share of the memory freed,
/// in footprint...
const Q_A3_BIS_SHARE: f64 = 0.9;
/// ...at this instant after the release...
const Q_A3_BIS_AT_MS: u64 = 1500;
// ...« reusable » is checked as Q-A4 (`reusable_row`, its own thresholds); and, for the delay
// at zero, A3 and A4 are not slower beyond the noise than at the default delay.

/// The cases of A3 and A4 the cost of the delay at zero is read on, by part, target and thread
/// count: each target of the settings (`a3_targets`, and `a3_alternate` when given), named as
/// `Target::name` of `kernels/src/part_a.rs` names it (a test reads that file), at each thread
/// count of the launches of A3 and A4 (`a_threads`).
fn a3_a4_expected(p: &Params) -> Vec<(&'static str, String, u64)> {
    let mut targets: Vec<String> = p
        .wholes(fields::A3_TARGETS)
        .iter()
        .map(|n| format!("{A3_GROW}{n}"))
        .collect();
    if let [a, b] = p.wholes(fields::A3_ALTERNATE)[..] {
        targets.push(format!("{A3_ALTERNATE}{a}-{b}"));
    }
    let threads = p.wholes(fields::A_THREADS);
    let mut out = Vec::new();
    for part in [fields::A3, fields::A4] {
        for target in &targets {
            for &n in &threads {
                out.push((part, target.clone(), n));
            }
        }
    }
    out
}

/// The beginnings of the names of the targets of A3 and A4, as the loads write them.
const A3_GROW: &str = "grow-";
const A3_ALTERNATE: &str = "alternate-";

/// Q-A3 bis: for each way of question 11, in its order (the delay at zero, then the nudge),
/// whether it suits; the first that suits is taken; none, question 11 goes back to the
/// maintainer with these figures.
fn q_a3_bis(comparisons: &[Value], cases: &[&Merged], p: &Params) -> Value {
    let last = a5_last(p);
    let returned_name = format!("returned_share_footprint_at_{Q_A3_BIS_AT_MS}ms");
    let nudge_at_ms = p.whole(fields::A5_NUDGE_DELAY_MS);
    let mut ways = Vec::new();
    // Set by the first way that decides: it suits, or it cannot be read.
    let mut choice: Option<String> = None;
    for way in RETURN_MODES {
        let Some(case) = a5_case(cases, RETURN_VARIANT, way) else {
            ways.push(json!({ "way": way, "suits": null, "why": "the mode did not run" }));
            if choice.is_none() {
                choice = Some(format!("not applied: the mode {way} did not run"));
            }
            continue;
        };
        // A trial may nudge after the instant the rule reads (a measure refuses it,
        // `check_complements`): the readings at that instant are then made before the nudge.
        if way == fields::NUDGE && nudge_at_ms > Q_A3_BIS_AT_MS {
            ways.push(json!({
                "way": way,
                fields::NUDGE_AT_MS: nudge_at_ms,
                "at_ms": Q_A3_BIS_AT_MS,
                "suits": null,
                "why": "the nudge comes after the instant the rule reads",
            }));
            if choice.is_none() {
                choice = Some(format!(
                    "not applied: whether {way} suits cannot be read (the nudge comes after \
                     the instant the rule reads), and no way before it suits"
                ));
            }
            continue;
        }
        let returned = case
            .stats
            .get(&returned_name)
            .filter(|s| s.count > 0)
            .map(|s| s.median);
        let gives_back = returned.map(|m| m >= Q_A3_BIS_SHARE);
        // Each way is judged by its own row.
        let (reusable_json, reusable) = reusable_row(case, last, true);
        // Moot: what left the footprint left the resident too; nothing reusable to judge, and
        // nothing that holds the way back.
        let reusable_ok = match reusable {
            Reusable::Holds | Reusable::Moot => Some(true),
            Reusable::Fails => Some(false),
            Reusable::NotApplied => None,
        };
        let (cost, cost_ok) = if way == fields::PURGE_ZERO {
            let compared: Vec<&Value> = comparisons
                .iter()
                .filter(|c| c["question"] == Q_A3_BIS_COMPLEMENT)
                .collect();
            let slower: Vec<Value> = compared
                .iter()
                .filter(|c| c["verdict"] == "a faster")
                .map(|c| json!({ fields::PART: c[fields::PART], fields::PARAMS: c[fields::PARAMS], "ratio_zero_over_default": c["ratio_b_over_a"] }))
                .collect();
            let expected = a3_a4_expected(p);
            let missing: Vec<Value> = expected
                .iter()
                .filter(|(part, target, threads)| {
                    !compared.iter().any(|c| {
                        c[fields::PART] == *part
                            && c[fields::PARAMS][fields::TARGET] == target.as_str()
                            && c[fields::PARAMS][fields::THREADS].as_u64() == Some(*threads)
                    })
                })
                .map(|(part, target, threads)| {
                    json!({ fields::PART: part, fields::TARGET: target, fields::THREADS: threads })
                })
                .collect();
            // One slowing read is enough to fail; holding needs every expected case compared.
            let ok = if !slower.is_empty() {
                Some(false)
            } else if expected.is_empty() || !missing.is_empty() {
                None
            } else {
                Some(true)
            };
            (
                json!({
                    "rule": "A3 and A4 not slower beyond the noise at the delay zero than at the default delay, in any case run (every target and thread count; DEC-130: any readable slowing counts); it holds only if each of A3 and A4 is compared at each target and thread count of the settings",
                    "compared": compared.len(),
                    "expected": expected.len(),
                    "not_compared": missing,
                    "slower_beyond_the_noise": slower,
                    "holds": ok,
                }),
                ok,
            )
        } else {
            (Value::Null, Some(true))
        };
        let suits = bench_runner::all_of(&[gives_back, reusable_ok, cost_ok]);
        ways.push(json!({
            "way": way,
            "returned_share_footprint_median": returned,
            "at_ms": Q_A3_BIS_AT_MS,
            "gives_back_enough": gives_back,
            "reusable": reusable_json,
            "reusable_does_not_hold_it_back": reusable_ok,
            "cost_on_a3_a4": cost,
            "suits": suits,
        }));
        if choice.is_none() {
            choice = match suits {
                Some(true) => Some(format!("{way}: the first way of question 11 that suits")),
                Some(false) => None,
                None => Some(format!(
                    "not applied: whether {way} suits cannot be read, and no way before it suits"
                )),
            };
        }
    }
    json!({
        "source": "the demand, docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md, « Complément 2 » (question 11 (a), DEC-129; DEC-130)",
        "rule": "a way suits if it gives back at least share of the memory freed, in footprint, at at_ms after the release (median over the processes); and « reusable » is checked as Q-A4 (at the last instant: the rise of Reclaimable covers at least 90 % of G; moot, when G is under 10 % of the memory freed, does not hold the way back); for purge-zero, also: A3 and A4 not slower beyond the noise than at the default delay. Among the ways that suit, the first in the order of question 11 (purge-zero, then nudge); if none suits, question 11 goes back to the maintainer with these figures",
        "read_only_if": "machine_at_rest is true in this result (the complements ask for a machine at rest)",
        fields::SHARE: Q_A3_BIS_SHARE,
        "at_ms": Q_A3_BIS_AT_MS,
        "variant": RETURN_VARIANT,
        "order": RETURN_MODES,
        "ways": ways,
        "choice": choice.unwrap_or_else(|| "none suits: question 11 goes back to the maintainer, with these figures".to_owned()),
    })
}

/// The noise rule as the result writes it (`noise_rule`): that of `bench_runner`, in its words,
/// with the step of the clock in the unit of the metric.
fn noise_rule() -> String {
    format!(
        "{}, the step being the larger resolution of the two in the unit of the metric (the step of the clock over the operations one timing holds; clock_tick), none for a metric without one (a share, a count). No ratio is written for a median at or below the resolution of its metric",
        noise_rule_text_with_the_clock()
    )
}

/// One comparison, by the common noise rule ([`noise_gap`], DEC-103) between the two medians,
/// with the tick of the clock in the unit of the metric: the larger of the two resolutions (the
/// step of the clock over the operations one timing holds), none when neither has one. Its
/// ratio is written only when the median of `a` is above the resolution of its metric.
fn pair(question: &str, a: &Merged, b: &Merged, metric: &str, sa: &Stats, sb: &Stats) -> Value {
    let resolution = |c: &Merged| c.resolutions.get(metric).copied().unwrap_or(0.0);
    let (ra, rb) = (resolution(a), resolution(b));
    let tick = Some(ra.max(rb)).filter(|&t| t > 0.0);
    let verdict =
        noise_gap((sa.median, sa.iqr()), (sb.median, sb.iqr()), tick).words("a faster", "b faster");
    let a_resolved = sa.median > ra;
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
        fields::PART: a.part,
        fields::PARAMS: a.params,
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
        "clock_tick": tick,
        "ratio_b_over_a": ratio,
        "ratio_not_written_because": ratio_note,
        "noise_threshold": noise_threshold(sa.iqr(), sb.iqr()),
        "verdict": verdict,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::{self, pinned_profile_mismatch};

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
    fn a_choice_of_builds_parts_or_modes_never_takes_the_published_name() {
        let named = |table: &[(&str, &str)]| {
            read_params(&lookup(table), false)
                .ok()
                .map(|p| p.variant_parts())
        };
        let parts = |list: &[&str]| Some(list.iter().map(|p| (*p).to_owned()).collect());
        assert_eq!(named(&[]), parts(&[]));
        assert_eq!(named(&[(PARTS_VAR, "D2,A1")]), parts(&["A1-D2"]));
        assert_eq!(named(&[(VARIANTS_VAR, "mimalloc3")]), parts(&["mimalloc3"]));
        assert_eq!(named(&[(A5_MODES_VAR, "idle")]), parts(&["idle"]));
        // The modes of A5 change nothing of a measure without it.
        assert_eq!(
            named(&[(PARTS_VAR, "A1"), (A5_MODES_VAR, "idle")]),
            parts(&["A1"])
        );
        // A part keeps the whole name refused to it.
        let part = PrepMemoire {
            params: read_params(&lookup(&[(PARTS_VAR, "A1")]), false).ok(),
            ..PrepMemoire::default()
        };
        if let Some(p) = &part.params {
            p.output().name(&p.variant_parts());
        }
        assert_eq!(
            part.default_output(),
            "bench/resultats/P1/prep-memoire-A1.json"
        );
        assert_eq!(part.full_output(), "bench/resultats/P1/prep-memoire.json");
    }

    /// A list is shorter than the default of the run: that of the complements when they are chosen.
    #[test]
    fn a_shorter_list_is_kept_from_the_whole_name() {
        const VARIABLE: &str = "T3DD_PREP_MEMOIRE_OF_THE_TEST";
        let setting = list(VARIABLE, "of_the_test", &[1000], 1).for_complements(&[100, 1000]);
        let kept = |complements: bool| {
            let read = read_setting(&lookup(&[(VARIABLE, "1000")]), &setting, complements);
            assert!(read.is_ok_and(|v| v == json!([1000])));
            bench_runner::short_lists().contains(&VARIABLE.to_owned())
        };
        assert!(!kept(false));
        assert!(kept(true));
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
            // A product past 64 bits: refused, never read as the small number it wraps to.
            &[
                ("T3DD_PREP_MEMOIRE_PARTS", "A1"),
                ("T3DD_PREP_MEMOIRE_RUNS", "9223372036854775808"),
                ("T3DD_PREP_MEMOIRE_ROUNDS", "2"),
            ],
            // A5 would allocate no whole block.
            &[
                ("T3DD_PREP_MEMOIRE_A5_BYTES", "65535"),
                ("T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES", "65536"),
            ],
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
    fn count_cap_reads_a6_in_fresh_processes_of_its_own() {
        // Where the loads publish what Rust's start-up allocated before `main`.
        let p = read_params(
            &lookup(&[("T3DD_PREP_MEMOIRE_VARIANTS", "count-cap,count-stats-alloc")]),
            false,
        );
        let Some(p) = p.ok() else {
            panic!("refused");
        };
        let a6: Vec<&str> = plan_launches(&p, 0)
            .iter()
            .filter(|l| l.parts == ["A6"])
            .map(|l| l.variant.name)
            .collect();
        assert!(!a6.is_empty());
        assert!(a6.iter().all(|&v| v == "count-cap"));
        assert!(
            plan_launches(&p, 0)
                .iter()
                .all(|l| l.fresh || l.parts != ["A6"])
        );
        // The small measure of the sheet: count-cap and A6 alone, accepted, A6 launches only.
        let alone = read_params(
            &lookup(&[
                ("T3DD_PREP_MEMOIRE_VARIANTS", "count-cap"),
                ("T3DD_PREP_MEMOIRE_PARTS", "A6"),
            ]),
            false,
        );
        let Some(alone) = alone.ok() else {
            panic!("count-cap and A6 alone refused");
        };
        let launches = plan_launches(&alone, 0);
        assert!(!launches.is_empty());
        assert!(launches.iter().all(|l| l.parts == ["A6"] && l.fresh));
        // As many as this run's share of the processes of A5.
        assert_eq!(
            launches.len() as u64,
            bench_runner::share_of_run(alone.whole("a5_processes"), alone.whole("runs"), 0)
        );
        // Over all runs, every process of A5 once.
        let all: u64 = (0..alone.whole("runs"))
            .map(|run| plan_launches(&alone, run).len() as u64)
            .sum();
        assert_eq!(all, alone.whole("a5_processes"));
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let at_m2 = test_support::M2_FEATURES;
        let cpu = test_support::aarch64_level(bench_runner::PREPARATORY_CPU_LEVEL, &at_m2);
        let compiled = |allocator: &str, version: Option<u32>, level: bool, debug: bool| {
            let on: &[&str] = if level { &at_m2 } else { &["neon"] };
            let mut described = test_support::described("aarch64", &at_m2, on, debug);
            described["allocator"] = json!(allocator);
            described["mimalloc_version"] = json!(version);
            described
        };
        let built_as_asked =
            |variant, compiled: &Value| built_as_asked(&cpu, variant, compiled).is_ok();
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
        // The variables `list`, sorted as the bench sorts its environment.
        let sorted = |list: &[(&str, &str)]| {
            bench_runner::sort_environment(
                list.iter()
                    .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                    .collect(),
                changes_the_allocators_build,
                situates_the_allocators_build,
            )
        };
        let recorded = sorted(&[("SDKROOT", "/sdk"), ("PATH", "/bin"), ("MAKEFLAGS", "-j4")]);
        assert_eq!(
            recorded,
            Ok(json!({ "MAKEFLAGS": "-j4", "SDKROOT": "/sdk" })
                .as_object()
                .cloned()
                .unwrap_or_default())
        );
        assert_eq!(
            sorted(&[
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
                ("mimalloc_purge_delay", "0"),
                ("Mimalloc_Verbose", "1"),
            ]),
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
                "Mimalloc_Verbose".to_owned(),
                "RANLIB_aarch64-apple-darwin".to_owned(),
                "RUSTFLAGS".to_owned(),
                "TARGET_RANLIB".to_owned(),
                "mimalloc_purge_delay".to_owned(),
            ])
        );
        // mimalloc reads its options whatever their case: the purge delay in lower case is
        // refused alone too.
        assert_eq!(
            sorted(&[("mimalloc_purge_delay", "0")]),
            Err(vec!["mimalloc_purge_delay".to_owned()])
        );
        // Shorter than the prefix, or another name: neither refused nor recorded.
        assert_eq!(
            sorted(&[("mimalloc", "1"), ("MIMALLO", "1")]),
            Ok(Map::new())
        );
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_loads() {
        let manifest = include_str!("../kernels/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }

    #[test]
    fn the_builds_share_one_build_folder_and_keep_their_programs_apart() {
        let cpu = test_support::aarch64_level(bench_runner::PREPARATORY_CPU_LEVEL, &["neon"]);
        let (system, m3) = (
            build_args(&VARIANTS[0], &cpu),
            build_args(&VARIANTS[1], &cpu),
        );
        let shared = format!(
            "build.build-dir=\"{}\"",
            bench_runner::back_to_root(KERNELS, &format!("{BUILD_FOLDER}/{SHARED_BUILD}"))
        );
        assert!(system.contains(&shared) && m3.contains(&shared));
        let target = |args: &[String]| {
            args.iter()
                .position(|a| a == "--target-dir")
                .and_then(|i| args.get(i + 1).cloned())
        };
        assert_ne!(target(&system), target(&m3));
        assert!(bench_runner::replay_in(KERNELS, m3).contains("build.build-dir"));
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
            "T3DD_PREP_MEMOIRE_COMPLEMENTS",
        ] {
            assert!(sheet.contains(name), "{name}");
        }
        for name in COMPLEMENTS.iter().chain(&ALL_A5_MODES) {
            assert!(sheet.contains(&format!("`{name}`")), "{name}");
        }
    }

    #[test]
    fn a_cache_line_wider_than_the_alignment_or_unread_is_refused() {
        let described =
            |machine: Value| json!({ "machine_cache_line_bytes": machine, "own_line_bytes": 128 });
        assert!(lines_hold(&described(json!(128))).is_ok());
        assert!(lines_hold(&described(json!(64))).is_ok());
        assert!(lines_hold(&described(json!(256))).is_err());
        assert!(lines_hold(&described(Value::Null)).is_err());
        assert!(lines_hold(&json!({ "machine_cache_line_bytes": 128 })).is_err());
        // An unread line: the refusal cites the cause the build wrote.
        let unread = json!({
            "machine_cache_line_bytes": null,
            "machine_cache_line_error": "sysctl hw.cachelinesize: no such control",
            "own_line_bytes": 128,
        });
        assert!(
            lines_hold(&unread)
                .err()
                .is_some_and(|why| why.contains("no such control"))
        );
    }

    #[test]
    fn the_rule_of_q_g1_reads_the_writes_made() {
        // Its one pairing reads the cost of a write made, which the loads write under that name,
        // not that of every packet, refusals of a full ring included, as the first measure did;
        // every packet's cost is compared under another question.
        let q_g1: Vec<&Pairing> = PAIRINGS.iter().filter(|p| p.question == Q_G1).collect();
        assert_eq!(q_g1.len(), 1);
        assert_eq!(q_g1[0].metrics, [Q_G1_METRIC]);
        let loads = include_str!("../kernels/src/part_g.rs");
        // The loads write it under the name of the file both share.
        assert_eq!(Q_G1_METRIC, fields::MADE_WRITE_NS);
        assert!(loads.contains("(fields::MADE_WRITE_NS, &w.made_packets)"));
        assert!(
            PAIRINGS
                .iter()
                .any(|p| p.part == "G" && p.question != Q_G1 && p.metrics == ["write_ns"])
        );
    }

    #[test]
    fn the_memory_freed_by_a5_is_what_its_whole_blocks_allocated() {
        // Before the lock: the settings give whole blocks, and less than one block is refused.
        let allocated = |bytes: &str, block: &str| {
            read_params(
                &lookup(&[
                    ("T3DD_PREP_MEMOIRE_A5_BYTES", bytes),
                    ("T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES", block),
                ]),
                true,
            )
            .ok()
            .map(|p| a5_allocated_bytes(&p.values))
        };
        // One block of 64 KiB, not the 100 000 bytes asked.
        assert_eq!(allocated("100000", "65536"), Some(65_536));
        assert_eq!(allocated("65535", "65536"), None);
        // The rules read what the processes wrote they allocated, the same in each.
        let case = |notes: &[Value]| {
            let mut c = Merged::new("mimalloc3", &json!({ "part": "A5", "params": {} }));
            c.info = notes.to_vec();
            a5_freed_mib(&c)
        };
        let one_block = json!({ "allocated_bytes": 65_536, "blocks": 1 });
        assert_eq!(case(&[one_block.clone(), one_block.clone()]), Some(0.0625));
        assert_eq!(case(&[json!({ "round": 0 })]), None);
        assert_eq!(
            case(&[one_block, json!({ "allocated_bytes": 131_072 })]),
            None
        );
    }

    /// Both complements, with `extra` settings.
    fn complements(extra: &[(&str, &str)], trial: bool) -> Result<Params, Stop> {
        let mut table = vec![("T3DD_PREP_MEMOIRE_COMPLEMENTS", "q-a2,q-a3-bis")];
        table.extend_from_slice(extra);
        read_params(&lookup(&table), trial)
    }

    #[test]
    fn the_complements_choose_their_builds_parts_defaults_and_output() {
        let Some(p) = complements(&[], false).ok() else {
            panic!("the complements' defaults refused");
        };
        assert_eq!(
            p.variants.iter().map(|v| v.name).collect::<Vec<_>>(),
            ["mimalloc3", "mimalloc2"]
        );
        assert_eq!(p.parts, ["A1", "A2", "A3", "A4", "A5"]);
        assert_eq!(p.output().published(), COMPLEMENTS_OUTPUT.published());
        assert!(p.variant_parts().is_empty());
        assert_eq!(p.values["a1_sizes"], json!([16, 64, 256, 512, 1024, 4096]));
        assert_eq!(p.values["a1_batches"], json!([100, 1000, 10_000]));
        assert_eq!(
            p.modes_of(&VARIANTS[1]),
            ["idle", "active", "purge-zero", "nudge"]
        );
        assert_eq!(p.modes_of(&VARIANTS[2]), ["idle", "active"]);
        // The first measure is unchanged: its sizes, one batch, its output.
        let Some(first) = read_params(&lookup(&[]), false).ok() else {
            panic!("defaults refused");
        };
        assert!(!first.complements());
        assert_eq!(first.output().published(), FIRST_OUTPUT.published());
        assert_eq!(first.values["a1_batches"], json!([1000]));
        assert_eq!(first.values["a1_sizes"], json!([16, 64, 256, 1024]));
        // One complement alone.
        let only = |name: &str| {
            read_params(&lookup(&[("T3DD_PREP_MEMOIRE_COMPLEMENTS", name)]), false).ok()
        };
        let Some(versions) = only("q-a2") else {
            panic!("q-a2 refused");
        };
        assert_eq!(versions.parts, ["A1", "A2", "A5"]);
        assert_eq!(versions.variant_parts(), ["q-a2"]);
        assert_eq!(versions.modes_of(&VARIANTS[1]), ["idle", "active"]);
        let Some(memory) = only("q-a3-bis") else {
            panic!("q-a3-bis refused");
        };
        assert_eq!(memory.variants.len(), 1);
        assert_eq!(memory.modes_of(&VARIANTS[1]), ["purge-zero", "nudge"]);
    }

    #[test]
    fn the_complements_refuse_what_their_rules_could_not_read() {
        for bad in [
            &[("T3DD_PREP_MEMOIRE_VARIANTS", "mimalloc3")][..],
            &[("T3DD_PREP_MEMOIRE_PARTS", "A1")],
            &[("T3DD_PREP_MEMOIRE_A5_MODES", "idle")],
            &[("T3DD_PREP_MEMOIRE_A_THREADS", "1,4,12")],
            &[("T3DD_PREP_MEMOIRE_A1_SIZES", "16,64,256")],
            &[("T3DD_PREP_MEMOIRE_A1_BATCH", "100")],
            &[("T3DD_PREP_MEMOIRE_A2_PAIRS", "1")],
            &[("T3DD_PREP_MEMOIRE_A5_TIMES_MS", "0,1000,5000")],
            &[("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "6000")],
            // Before the last reading, but after the instant Q-A3 bis reads.
            &[("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "1501")],
        ] {
            assert!(complements(bad, false).is_err(), "{bad:?}");
        }
        assert!(read_params(&lookup(&[("T3DD_PREP_MEMOIRE_COMPLEMENTS", "q-a4")]), false).is_err());
        // A measure of the complements runs only on a machine at rest; a trial, or the first
        // measure, may run on a busy one.
        // Each setting of the check of a machine at rest is refused once set, whatever its
        // value: its own default, as `bench_runner` writes it, as well as values that would
        // let a busy machine pass (0 and 5000; 1, the one that lets compilers run through
        // `T3DD_BENCH_ALLOW_COMPILERS`); and the message names the value set.
        for setting in rest_check_settings() {
            let name = setting.variable;
            for value in [setting.default.written().as_str(), "0", "1", "5000"] {
                let busy = (name, value);
                let refused = complements(&[busy], false);
                assert!(
                    matches!(&refused, Err(Stop::Usage(m)) if m.starts_with(&format!("{name}={value}:"))),
                    "{busy:?}"
                );
                assert!(complements(&[busy], true).is_ok(), "{busy:?}");
                assert!(read_params(&lookup(&[busy]), false).is_ok(), "{busy:?}");
            }
        }
        for setting in FREE_SHARED_SETTINGS {
            let name = setting.variable;
            assert!(complements(&[(name, "0")], false).is_ok(), "{name}");
        }
        // The changes of the clock read for its step and the factor of the noise rule touch
        // neither the wait for a machine at rest nor its check: a measure takes them.
        for free in [
            (bench_runner::CLOCK_STEP_CHANGES.variable, "2000"),
            (bench_runner::NOISE_IQR.variable, "2500"),
        ] {
            assert!(complements(&[free], false).is_ok(), "{free:?}");
        }
        // A trial may leave out what the rules read (they then say « not applied »), not the
        // nudge.
        assert!(complements(&[("T3DD_PREP_MEMOIRE_A_THREADS", "1")], true).is_ok());
        assert!(complements(&[("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "6000")], true).is_err());
        assert!(complements(&[("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "3000")], true).is_ok());
        // At the instant Q-A3 bis reads: allowed; after it, without complement 2: allowed.
        assert!(complements(&[("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "1500")], false).is_ok());
        let versions_only = [
            ("T3DD_PREP_MEMOIRE_COMPLEMENTS", "q-a2"),
            ("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "3000"),
        ];
        assert!(read_params(&lookup(&versions_only), false).is_ok());
    }

    #[test]
    fn only_the_launches_of_the_mode_purge_zero_get_the_delay_at_zero() {
        let Some(p) = complements(&[], false).ok() else {
            panic!("refused");
        };
        let launches: Vec<(u64, Launch)> = (0..3)
            .flat_map(|run| plan_launches(&p, run).into_iter().map(move |l| (run, l)))
            .collect();
        let labelled = |variant: &str, label: &str| {
            launches
                .iter()
                .filter(|(_, l)| l.variant.name == variant && l.label.ends_with(label))
                .count()
        };
        for variant in ["mimalloc3", "mimalloc2"] {
            assert_eq!(labelled(variant, "-allocators"), 3, "{variant}");
        }
        assert_eq!(labelled("mimalloc3", "-a3-a4"), 3);
        assert_eq!(labelled("mimalloc3", "-a3-a4-purge-zero"), 3);
        assert_eq!(labelled("mimalloc2", "-a3-a4"), 0);
        // The parts of each launch are those its complements run in its build.
        for (_, l) in &launches {
            let theirs = complement_parts(&p.complements, l.variant.name);
            assert!(l.parts.iter().all(|x| theirs.contains(x)), "{}", l.label);
            if l.label.ends_with("-allocators") {
                assert_eq!(l.parts, ["A1", "A2"], "{}", l.label);
            } else if l.label.contains("-a3-a4") {
                assert_eq!(l.parts, ["A3", "A4"], "{}", l.label);
            }
        }
        let a5 = |variant: &str, mode: &str| {
            launches
                .iter()
                .filter(|(_, l)| l.variant.name == variant && l.parts == ["A5"] && l.mode == mode)
                .count()
        };
        for mode in ALL_A5_MODES {
            assert_eq!(a5("mimalloc3", mode), 10, "{mode}");
        }
        assert_eq!(a5("mimalloc2", "idle") + a5("mimalloc2", "active"), 20);
        assert_eq!(
            a5("mimalloc2", fields::PURGE_ZERO) + a5("mimalloc2", fields::NUDGE),
            0
        );
        for (run, l) in &launches {
            let zero = l.label.ends_with("-a3-a4-purge-zero") || l.mode == fields::PURGE_ZERO;
            assert_eq!(l.purge_delay_zero, zero, "{}", l.label);
            assert_eq!(
                launch_params(&p, l, *run)["purge_delay_zero"],
                json!(zero),
                "{}",
                l.label
            );
            let given = l.allocator_environment();
            assert_eq!(
                given,
                if zero {
                    json!({ "MIMALLOC_PURGE_DELAY": "0" })
                } else {
                    json!({})
                }
            );
        }
        // A3's cycles over the runs, in each of the two launches of A3 and A4.
        let cycles: u64 = launches
            .iter()
            .filter(|(_, l)| l.label.ends_with("-a3-a4-purge-zero"))
            .map(|(run, l)| {
                launch_params(&p, l, *run)["a3_cycles"]
                    .as_u64()
                    .unwrap_or(0)
            })
            .sum();
        assert_eq!(cycles, 1000);
        // What a process saw against what it was given.
        let zero = json!({ "MIMALLOC_PURGE_DELAY": "0" });
        let seen = |env: Value| json!({ "allocator_environment": env });
        assert!(environment_seen_as_given(&seen(zero.clone()), &zero).is_ok());
        assert!(environment_seen_as_given(&seen(json!({})), &zero).is_err());
        assert!(environment_seen_as_given(&seen(zero.clone()), &json!({})).is_err());
        assert!(environment_seen_as_given(&json!({}), &json!({})).is_err());
    }

    /// A comparison of complement 1 at the rule's parameters but `bytes` and `order` (A2 when
    /// `order` is empty), with these medians and interquartile ranges.
    fn q_a2_comparison(bytes: u64, order: &str, v2: f64, v3: f64, iqr: f64) -> Value {
        let (part, params) = if order.is_empty() {
            (
                "A2",
                json!({ "bytes": bytes, "pairs": 4, "set": "allocators", "threads": 8 }),
            )
        } else {
            (
                "A1",
                json!({ "batch": 1000, "bytes": bytes, "free_order": order, "set": "allocators", "threads": 8 }),
            )
        };
        let resolution = 0.01;
        let verdict =
            noise_gap((v2, iqr), (v3, iqr), Some(resolution)).words("a faster", "b faster");
        json!({
            "question": Q_A2_COMPLEMENT, "part": part, "params": params, "metric": fields::NS_PER_PAIR,
            "median_a": v2, "median_b": v3, "iqr_a": iqr, "iqr_b": iqr, "resolution_b": resolution,
            "noise_threshold": noise_threshold(iqr, iqr), "verdict": verdict,
        })
    }

    #[test]
    fn q_a2_takes_the_geometric_mean_of_the_ratios_beyond_the_noise() {
        let Some(p) = complements(&[], false).ok() else {
            panic!("refused");
        };
        // Every case at 10 ns for both: all in the noise.
        let all = |v2_at_1k: f64| -> Vec<Value> {
            let mut out = Vec::new();
            for bytes in Q_A2_RULE_SIZES {
                let v2 = if bytes == 1024 { v2_at_1k } else { 10.0 };
                for order in ["reverse", "same", ""] {
                    out.push(q_a2_comparison(bytes, order, v2, 10.0, 0.5));
                }
            }
            // Outside the rule (512 bytes): never counted.
            out.push(q_a2_comparison(512, "reverse", 1.0, 10.0, 0.5));
            out
        };
        let rule = q_a2_combination(&all(10.0), &[], &p);
        assert_eq!(rule["cases"].as_array().map(Vec::len), Some(12));
        assert_eq!(rule["geometric_mean"], json!(1.0));
        assert!(
            rule["verdict"]
                .as_str()
                .is_some_and(|v| v.contains("measured again"))
        );
        // Version 2 twice as fast at 1 KiB (three cases): mean 0.5^(3/12); no A5 read.
        let rule = q_a2_combination(&all(5.0), &[], &p);
        let mean = rule["geometric_mean"].as_f64().unwrap_or(0.0);
        assert!((mean - 0.5f64.powf(0.25)).abs() < 1e-12, "{mean}");
        assert!(
            rule["verdict"]
                .as_str()
                .is_some_and(|v| v.contains("condition on the memory is open"))
        );
        // Version 2 slower at 1 KiB: version 3 stays.
        let rule = q_a2_combination(&all(20.0), &[], &p);
        assert!(rule["geometric_mean"].as_f64().is_some_and(|m| m > 1.0));
        assert!(
            rule["verdict"]
                .as_str()
                .is_some_and(|v| v.contains("not under 1"))
        );
        // A case missing: not applied.
        let rule = q_a2_combination(&all(5.0)[1..], &[], &p);
        assert!(rule["geometric_mean"].is_null());
        assert!(
            rule["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("not applied"))
        );
        // The memory: version 2 gives back less than version 3 beyond the noise at an instant.
        let a5 = |variant: &'static str, mode: &str, share: f64| {
            let mut m = Merged::new(
                variant,
                &json!({ "id": format!("A5/{variant}/{mode}"), "part": "A5", "candidate": variant,
                         "params": { "mode": mode } }),
            );
            m.samples
                .insert("returned_share_footprint_at_1500ms".into(), vec![share; 5]);
            m.finish();
            m
        };
        let cases = [
            a5("mimalloc3", "active", 0.9),
            a5("mimalloc2", "active", 0.1),
        ];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = q_a2_combination(&all(5.0), &refs, &p);
        assert_eq!(rule["memory_condition"]["holds"], json!(false));
        assert!(
            rule["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("version 3 stays"))
        );
        let cases = [
            a5("mimalloc3", "active", 0.0),
            a5("mimalloc2", "active", 0.0),
        ];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = q_a2_combination(&all(5.0), &refs, &p);
        assert_eq!(rule["memory_condition"]["holds"], json!(true));
        assert!(
            rule["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("version 2 replaces"))
        );
    }

    #[test]
    fn the_purge_delay_and_its_candidate_follow_the_loads() {
        let loads = include_str!("../kernels/src/global.rs");
        let suffix = PURGE_ZERO_CANDIDATE.strip_prefix(RETURN_VARIANT);
        assert!(suffix.is_some(), "{PURGE_ZERO_CANDIDATE}");
        for written in [
            format!(
                "pub const PURGE_ZERO_SUFFIX: &str = \"{}\";",
                suffix.unwrap_or_default()
            ),
            // The build of complement 2 names its allocator as the command names the build.
            // (the feature by its literal, the only form `cfg!` reads; the name from the file
            // both share).
            format!(
                "cfg!(feature = \"{RETURN_VARIANT}\") {{\n    fields::{}",
                RETURN_VARIANT.to_uppercase()
            ),
        ] {
            assert!(loads.contains(&written), "{written}");
        }
    }

    #[test]
    fn the_names_of_the_targets_of_a3_follow_the_loads() {
        let loads = include_str!("../kernels/src/part_a.rs");
        for written in [
            format!("Target::Grow(n) => format!(\"{A3_GROW}{{n}}\")"),
            format!("Target::Alternate(a, b) => format!(\"{A3_ALTERNATE}{{a}}-{{b}}\")"),
        ] {
            assert!(loads.contains(&written), "{written}");
        }
    }

    #[test]
    fn the_orders_of_release_of_a1_follow_the_loads() {
        let loads = include_str!("../kernels/src/part_a.rs");
        let [reverse, same] = Q_A2_RULE_A1_ORDERS;
        for written in [
            // Each order's name, taken from the file both share.
            format!("FreeOrder::Lifo => fields::{}", reverse.to_uppercase()),
            format!("FreeOrder::Fifo => fields::{}", same.to_uppercase()),
            "for order in [FreeOrder::Lifo, FreeOrder::Fifo]".to_owned(),
        ] {
            assert!(loads.contains(&written), "{written}");
        }
        // These two orders, and no other.
        let orders: Vec<&str> = loads
            .split_once("enum FreeOrder {")
            .and_then(|(_, rest)| rest.split_once('}'))
            .map(|(body, _)| {
                body.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with("//"))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(orders, ["Lifo,", "Fifo,"]);
    }

    #[test]
    fn q_a3_bis_takes_the_first_way_that_suits() {
        let Some(p) = complements(&[], false).ok() else {
            panic!("refused");
        };
        // 1 GiB freed; a way gives back `share` at 1.5 s; at 5 s, G = 900 MiB, all of it
        // reclaimable.
        let way = |mode: &str, share: f64| {
            let mut m = Merged::new(
                "mimalloc3",
                &json!({ "id": format!("A5/{mode}"), "part": "A5", "candidate": "mimalloc3",
                         "params": { "mode": mode } }),
            );
            for (name, value) in [
                ("returned_share_footprint_at_1500ms", share),
                ("returned_mib_footprint_at_5000ms", 900.0),
                ("returned_mib_resident_at_5000ms", 0.0),
                ("reclaimable_before_allocation_mib", 0.0),
                ("reclaimable_at_5000ms_mib", 900.0),
                ("reclaimable_gain_share_of_kept_resident_at_5000ms", 1.0),
            ] {
                m.samples.insert(name.into(), vec![value; 4]);
            }
            // Each process wrote what it allocated: 1 GiB in whole blocks.
            m.info = vec![json!({ "allocated_bytes": 1u64 << 30 }); 4];
            m.finish();
            m
        };
        // Every case of A3 and A4 the settings ask for, compared; the first with `verdict`.
        let cost = |verdict: &str| -> Vec<Value> {
            a3_a4_expected(&p)
                .into_iter()
                .enumerate()
                .map(|(i, (part, target, threads))| {
                    json!({ "question": Q_A3_BIS_COMPLEMENT, "part": part,
                            "params": { "set": "allocators", "target": target, "threads": threads },
                            "verdict": if i == 0 { verdict } else { "in the noise" },
                            "ratio_b_over_a": 1.5 })
                })
                .collect()
        };
        assert_eq!(
            a3_a4_expected(&p).len(),
            2 * (p.wholes("a3_targets").len() + 1) * p.wholes("a_threads").len()
        );
        let cases = [way(fields::PURGE_ZERO, 0.95), way(fields::NUDGE, 0.95)];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = q_a3_bis(&cost("in the noise"), &refs, &p);
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.starts_with("purge-zero"))
        );
        // Each way is judged by its row of « reusable »; Q-A4 rules on the mode active only.
        for way in 0..2 {
            assert_eq!(rule["ways"][way]["reusable"]["ruled"], json!(true));
        }
        let q_a4 = reusable_rule(&refs, &p);
        assert!(
            q_a4["rows"]
                .as_array()
                .is_some_and(|rows| rows.iter().all(|r| r["ruled"] == json!(false)))
        );
        // One case of A3 or A4 not compared: the delay at zero cannot be judged, and it comes
        // first.
        let rule = q_a3_bis(&cost("in the noise")[1..], &refs, &p);
        assert_eq!(rule["ways"][0]["cost_on_a3_a4"]["holds"], Value::Null);
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.starts_with("not applied"))
        );
        // The delay at zero slows A3 beyond the noise: the nudge.
        let rule = q_a3_bis(&cost("a faster"), &refs, &p);
        assert_eq!(rule["ways"][0]["suits"], json!(false));
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.starts_with("nudge"))
        );
        // Neither gives back 90 %: back to the maintainer.
        let cases = [way(fields::PURGE_ZERO, 0.5), way(fields::NUDGE, 0.2)];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = q_a3_bis(&cost("in the noise"), &refs, &p);
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.contains("goes back to the maintainer"))
        );
        // A3 and A4 not compared: the delay at zero cannot be judged, and it comes first.
        let cases = [way(fields::PURGE_ZERO, 0.95), way(fields::NUDGE, 0.95)];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = q_a3_bis(&[], &refs, &p);
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.starts_with("not applied"))
        );
        // A trial that nudges after the instant the rule reads: the nudge cannot be judged by
        // readings made before it; the delay at zero, when it decides, still does.
        let Some(late) = complements(&[("T3DD_PREP_MEMOIRE_A5_NUDGE_DELAY_MS", "3000")], true).ok()
        else {
            panic!("refused");
        };
        let rule = q_a3_bis(&cost("a faster"), &refs, &late);
        assert_eq!(rule["ways"][0]["suits"], json!(false));
        assert_eq!(rule["ways"][1]["suits"], Value::Null);
        assert!(
            rule["ways"][1]["why"]
                .as_str()
                .is_some_and(|w| w.contains("after the instant the rule reads"))
        );
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.starts_with("not applied"))
        );
        let rule = q_a3_bis(&cost("in the noise"), &refs, &late);
        assert!(
            rule["choice"]
                .as_str()
                .is_some_and(|c| c.starts_with("purge-zero"))
        );
        // The delay at zero slows A3, and the reclaimable memory of the nudge could not be
        // read: the nudge, second, cannot be judged, and no way before it suits.
        let mut unread = way(fields::NUDGE, 0.95);
        unread
            .samples
            .remove("reclaimable_gain_share_of_kept_resident_at_5000ms");
        let cases = [way(fields::PURGE_ZERO, 0.95), unread];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = q_a3_bis(&cost("a faster"), &refs, &p);
        assert_eq!(rule["ways"][0]["suits"], json!(false));
        assert_eq!(
            rule["ways"][1]["reusable_does_not_hold_it_back"],
            Value::Null
        );
        assert_eq!(rule["ways"][1]["suits"], Value::Null);
        assert_eq!(
            rule["choice"],
            json!("not applied: whether nudge suits cannot be read, and no way before it suits")
        );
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
            m.samples
                .insert(fields::NS_PER_PAIR.into(), vec![median; 5]);
            m.resolutions.insert(fields::NS_PER_PAIR.into(), 6.0);
            m.finish();
            m
        };
        let cases = [
            case("system", "system", 8, 20.0),
            case("mimalloc3", "mimalloc3", 8, 5.0),
            case("mimalloc3", "mimalloc3", 4, 5.0),
            case("system", "system", 4, 20.0),
            case("mimalloc2", "mimalloc2", 8, 4.0),
        ];
        let refs: Vec<&Merged> = cases.iter().collect();
        let (comparisons, unanswered) = compare(&refs, &PAIRINGS.iter().collect::<Vec<_>>());
        let found: Vec<&Value> = comparisons
            .iter()
            .filter(|c| c["question"] == "Q-A1")
            .collect();
        assert_eq!(found.len(), 1);
        // Neither moving, 15 ns apart, beyond 1.5 ticks of 6 ns: read, by the common rule.
        assert_eq!(found[0]["verdict"], "b faster");
        assert_eq!(found[0]["clock_tick"], 6.0);
        assert_eq!(found[0]["params"]["threads"], 8);
        assert_eq!(found[0]["ratio_b_over_a"], json!(0.25));
        // mimalloc 2 at 4 ns, under the resolution of 6 ns: no ratio, and the reason; 1 ns from
        // mimalloc 3, neither moving: below the clock's resolution.
        let q_a2: Vec<&Value> = comparisons
            .iter()
            .filter(|c| c["question"] == "Q-A2")
            .collect();
        assert_eq!(q_a2.len(), 1);
        assert!(q_a2[0]["ratio_b_over_a"].is_null());
        assert!(q_a2[0]["ratio_not_written_because"].is_string());
        assert_eq!(q_a2[0]["verdict"], "below the clock's resolution");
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
            // Each process wrote what it allocated: 1 GiB in whole blocks.
            m.info = vec![json!({ "allocated_bytes": 1u64 << 30 }); 3];
            m
        };
        let cases = [case("active", 850.0), case("idle", 400.0)];
        let refs: Vec<&Merged> = cases.iter().collect();
        let rule = reusable_rule(&refs, &p);
        assert_eq!(rule["at_ms"], json!(5000));
        assert_eq!(rule["rows"][0]["verdict"], json!("reusable stays"));
        assert_eq!(rule["rows"][0]["freed_mib"], json!(1024.0));
        // The memory freed lives in the rows alone: a number, or null when no process wrote it.
        assert!(rule.get("freed_mib").is_none());
        assert_eq!(rule["rows"][0]["ruled"], json!(true));
        // No process wrote what it allocated: null, and the rule is not applied.
        let mut unwritten = case("active", 850.0);
        unwritten.info.clear();
        let unwritten_rule = reusable_rule(&[&unwritten], &p);
        assert!(unwritten_rule["rows"][0]["freed_mib"].is_null());
        assert!(
            unwritten_rule["rows"][0]["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("not applied"))
        );
        // Processes that wrote different figures: null too, and the rule is not applied.
        let mut differing = case("active", 850.0);
        differing.info = vec![
            json!({ "allocated_bytes": 1u64 << 30 }),
            json!({ "allocated_bytes": 1u64 << 29 }),
        ];
        let differing_rule = reusable_rule(&[&differing], &p);
        assert!(differing_rule["rows"][0]["freed_mib"].is_null());
        assert!(
            differing_rule["rows"][0]["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("not applied"))
        );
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
    fn the_launch_order_is_drawn_from_the_seed() {
        let mut order: Vec<u32> = (0..8).collect();
        SplitMix64::new(1).shuffle(&mut order);
        let mut again: Vec<u32> = (0..8).collect();
        SplitMix64::new(1).shuffle(&mut again);
        assert_eq!(order, again);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..8).collect::<Vec<_>>());
    }
}
