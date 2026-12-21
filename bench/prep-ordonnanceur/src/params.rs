//! The settings of the bench: one environment variable each, `T3DD_PREP_ORDONNANCEUR_<NAME>`,
//! with a default for a measure and a shorter one for a trial. All are read and checked before
//! the lock and the build; one not understood stops the run (exit status 2).

use crate::candidates::CANDIDATES;
use crate::fields;
use crate::rules;
use bench_runner::{DERIVED, Stop, list_items, setting_text};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The prefix of every setting of this bench.
pub const PREFIX: &str = "T3DD_PREP_ORDONNANCEUR_";

/// The length of `items` joined by commas: the room [`joined`] writes them in.
const fn joined_len(items: &[&str]) -> usize {
    let mut len = items.len().saturating_sub(1);
    let mut index = 0;
    while index < items.len() {
        len += items[index].len();
        index += 1;
    }
    len
}

/// `items` joined by commas, at compile time, in a room of `N` bytes ([`joined_len`]).
const fn joined<const N: usize>(items: &[&str]) -> [u8; N] {
    let mut out = [0; N];
    let (mut at, mut index) = (0, 0);
    while index < items.len() {
        if index > 0 {
            out[at] = b',';
            at += 1;
        }
        let bytes = items[index].as_bytes();
        let mut byte = 0;
        while byte < bytes.len() {
            out[at] = bytes[byte];
            at += 1;
            byte += 1;
        }
        index += 1;
    }
    out
}

/// The text of the bytes [`joined`] writes: whole texts and commas, so always text.
const fn joined_str(bytes: &'static [u8]) -> &'static str {
    match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => panic!("texts joined by commas are text"),
    }
}

/// A list of names joined by commas, made at compile time from the list itself: a default that
/// names every item of a list is never written a second time beside it.
macro_rules! joined_text {
    ($items:expr) => {{
        const BYTES: [u8; joined_len($items)] = joined($items);
        joined_str(&BYTES)
    }};
}

/// What a setting holds.
#[derive(Clone, Copy)]
pub enum Kind {
    /// A whole number, at least this.
    Whole(u64),
    /// An even whole number, at least the first, at most the second.
    EvenIn(u64, u64),
    /// A whole number, at least the first, at most the second.
    WholeIn(u64, u64),
    /// Whole numbers separated by commas, each at least this; at least one.
    Wholes(u64),
    /// Whole numbers, each at least this: a set, a number given twice kept once.
    WholesOnce(u64),
    /// Whole numbers, each from the first to the second.
    WholesIn(u64, u64),
    /// A real number, at least the first, at most the second.
    Real(f64, f64),
    /// Names separated by commas, each among these; at least one.
    Names(&'static [&'static str]),
    /// One name among these.
    Name(&'static [&'static str]),
    /// A whole number at least this, or `auto`: the logical processors given to the process
    /// (`available_parallelism`).
    WholeOrAuto(u64),
    /// A whole number, or `auto`: drawn from the clock when read. Either way the result
    /// writes the number, so that a run can be replayed in the same order.
    Seed,
    /// A path, relative to the root of the repository or absolute.
    Path,
    /// Counts of threads said by what the machine has (DEC-148), separated by commas: each a
    /// whole number from 1, `fast` (the cores of the fastest level) or `all` (the logical
    /// processors given to the process); at least one. The measured program reads them on the
    /// machine, and the result writes what they said.
    Counts,
}

/// The words of [`Kind::Counts`] that are not numbers (the probe's `participants.rs`).
pub const COUNT_WORDS: [&str; 2] = [fields::FAST, fields::ALL];

/// One setting: its name after [`PREFIX`], its default for a measure and for a trial, what it
/// holds, and what it means (written in README.md, the table « Réglages »).
pub struct Setting {
    pub name: &'static str,
    pub measure: &'static str,
    pub trial: &'static str,
    pub kind: Kind,
}

/// The parts, in the order a run takes them.
pub const PARTS: [&str; 15] = [
    "A",
    "Aservice",
    "Aprobe",
    "A5",
    "A5start",
    "B",
    "B4",
    "C",
    fields::C4,
    fields::C5,
    "D",
    "D2nd",
    "E",
    "F",
    "E2",
];

/// The runs of the bench, each its parts, its result and its command (`RUN`): the main measure,
/// and the measures that follow it, each with a result of its own so that none overwrites
/// another (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 and §12, « Avant la porte »).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Run {
    /// The main measure (parts A to F).
    Main,
    /// E2, the low power mode on (the maintainer switches it).
    LowPower,
    /// The second pass of the demand: C4, C5, D2nd.
    SecondPass,
    /// The remeasure on a calm machine: A with its three service series and the probe, A5, B, B4
    /// with its two methods, C with its fitting series, D.
    Calm,
    /// A launch already bridled, typed by the maintainer under `taskpolicy -c utility`.
    BridledUtility,
    /// A launch already bridled, typed by the maintainer under `taskpolicy -b`.
    BridledBackground,
    /// E2 again, on mains power, the low power mode on.
    LowPowerOnMains,
}

/// The parts of the main measure, the default of `PARTS`.
const MAIN_PARTS: &str = "A,A5,B,B4,C,D,E,F";

/// Each run: its name in `RUN`, its parts.
pub const RUNS: [(Run, &str, &str); 7] = [
    (Run::Main, "main", MAIN_PARTS),
    (Run::LowPower, "low-power", "E2"),
    (Run::SecondPass, "second-pass", joined_text!(&SECOND_PASS)),
    (Run::Calm, "calm", "A,Aservice,Aprobe,A5,B,B4,C,D"),
    (Run::BridledUtility, "bridled-utility", "A5start"),
    (Run::BridledBackground, "bridled-background", "A5start"),
    (Run::LowPowerOnMains, "low-power-on-mains", "E2"),
];

/// The defaults of a run of their own, where the run asks another value than the setting's: the
/// calm remeasure's slice of part A, ten times longer (2 000 µs), where a step of the clock weighs
/// about 0.002 % of a slice and the medians of the threads are no longer rounded to it
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 1, question 7: « at a resolution that makes the noise
/// readable »). That step, 41.67 ns, is the one read on the measuring machine: the default holds
/// for this bench there, and on any other machine `slice_in_clock_steps` says whether the slice
/// is enough. The slice of Aservice, its own: 1 000 µs, four slices in an image's computing part
/// (4 167 µs at 120 images a second and a share of 0.5), five times the resolution of the 200 µs
/// slice. Given, the setting wins (REG-5, `docs/regles/10-tout-reglable.md`). For a trial and
/// a measure alike.
const RUN_DEFAULTS: [(Run, &str, &str); 2] = [
    (Run::Calm, A_SLICE_US_SETTING, "2000"),
    (Run::Calm, A_SERVICE_SLICE_US_SETTING, "1000"),
];

/// The names `RUN` takes: `auto`, then those of [`RUNS`], taken from it.
const RUN_NAMES: [&str; RUNS.len() + 1] = {
    let mut names = [DERIVED; RUNS.len() + 1];
    let mut index = 0;
    while index < RUNS.len() {
        names[index + 1] = RUNS[index].1;
        index += 1;
    }
    names
};

/// The name of `run` in `RUN`.
pub fn run_name(run: Run) -> &'static str {
    RUNS.iter()
        .find(|(r, _, _)| *r == run)
        .map_or("", |(_, name, _)| name)
}

/// The run named `name` in `RUN`, and its parts; none for `auto`.
fn named_run(name: &str) -> Option<(Run, &'static str)> {
    RUNS.iter()
        .find(|(_, n, _)| *n == name)
        .map(|&(run, _, parts)| (run, parts))
}

/// The service series of part Aservice (the probe's `placement.rs`).
pub const SERVICE_SERIES: [&str; 3] = [fields::ECONOMY, fields::IDLE, fields::IDLE_WHILE_IMAGING];
/// The parts of the second pass of the demand (« Seconde passe (2026-11-18) »): C4 and C5, and
/// part D again with the candidates of the second pass. Run alone, they write a result of their
/// own beside the main one; a measure runs the three together.
pub const SECOND_PASS: [&str; 3] = [fields::C4, fields::C5, "D2nd"];
/// The deque of Chase and Lev, the form C4 and C5 read the others against (T-NON-11).
pub const CHASE_LEV: &str = fields::CROSSBEAM_DEQUE;
/// The fixed-capacity stealing queue C4 reads against Chase and Lev.
pub const FIXED_CAPACITY: &str = fields::ST3;
/// The queues of C4 and C5 (the probe's `stealing.rs`).
pub const QUEUES: [&str; 2] = [CHASE_LEV, FIXED_CAPACITY];
/// How many of [`CANDIDATES`] part D plays, the first ones: the second pass (D2nd) plays them all.
const D_CANDIDATE_COUNT: usize = 4;
/// The candidates of part D, the first of [`CANDIDATES`]: the second pass adds the others.
const D_CANDIDATES: &[&str] = CANDIDATES.split_at(D_CANDIDATE_COUNT).0;
/// The default of `D_CANDIDATES`, in a measure as in a trial: every candidate of part D.
const D_CANDIDATES_DEFAULT: &str = joined_text!(D_CANDIDATES);
/// The default of `D2ND_CANDIDATES`, in a measure as in a trial: every candidate of part D2nd.
const D2ND_CANDIDATES_DEFAULT: &str = joined_text!(&CANDIDATES);
/// The default of `A_MODES`, in a measure as in a trial: every mode of part A.
const A_MODES_DEFAULT: &str = joined_text!(&MODES);
/// The default of `A_SERVICE_SERIES`, in a measure as in a trial: every series.
const A_SERVICE_SERIES_DEFAULT: &str = joined_text!(&SERVICE_SERIES);
/// The default of `B_PAIRS`, in a measure as in a trial: every pair.
const B_PAIRS_DEFAULT: &str = joined_text!(&PAIRS);
/// The modes of part A (the demand's table), by the probe's names.
pub const MODES: [&str; 8] = [
    fields::NONE,
    fields::INTERACTIVE,
    fields::INTERACTIVE_4,
    fields::USER_INITIATED,
    fields::DEFAULT,
    fields::UTILITY,
    fields::BACKGROUND,
    fields::ROUND_ROBIN_47,
];
/// The ways A5 bridles the process (`taskpolicy`): background (`-b`), utility clamp
/// (`-c utility`).
pub const BRIDLES: [&str; 2] = [fields::BACKGROUND, fields::UTILITY];
/// The pairs of part B, waker then sleeper.
pub const PAIRS: [&str; 3] = [
    fields::FRAME_FRAME,
    fields::FRAME_SERVICE,
    fields::SERVICE_FRAME,
];
/// The loads of part D.
pub const LOADS: [&str; 4] = [fields::D1, fields::D2, fields::D3, fields::D4];

/// The most means of packets of an outcome without bound of C2 and C3 on a thread
/// (`C_PACKET_ROOM`): 2^20, eight megabytes a thread and an outcome, far above what a median
/// needs; above, the room made before each series would be absurd. Part of what the setting is,
/// not a setting (README.md, « Ce qui n'est pas un réglage »).
pub const MOST_PACKET_ROOM: u64 = 1 << 20;
/// The bounds of the probe's loop, those of `task.throttle.probe_iterations` in the design: part
/// of what the settings are, not settings (README.md, « Ce qui n'est pas un réglage »).
const LEAST_PROBE_ITERATIONS: u64 = 256;
const MOST_PROBE_ITERATIONS: u64 = 1 << 20;
// The settings of the probe's levels that the command reads and forwards, each named once; those
// the probe's words name too are in `probe_options`.
/// The starts of the comparison of the calm run.
pub const LEVEL_STARTS_SETTING: &str = "PROBE_LEVEL_STARTS";
/// The long measure of that comparison.
pub const LEVEL_LONG_CALIBRATION_SETTING: &str = "PROBE_LEVEL_LONG_CALIBRATION_MS";
/// The pause between two starts.
pub const LEVEL_START_PAUSE_SETTING: &str = "PROBE_LEVEL_START_PAUSE_MS";
/// The margin between the levels of cores.
pub const LEVELS_MARGIN_SETTING: &str = "PROBE_LEVELS_MARGIN";
/// The share of a period the waker of B4 spins, as the denominator of a fraction of it.
pub const SPIN_FRACTION_SETTING: &str = "SPIN_FRACTION_DENOMINATOR";
/// The resolutions of the clock a probe lasts at least.
pub const RESOLUTION_MULTIPLE_SETTING: &str = "PROBE_RESOLUTION_MULTIPLE";

/// The bounds of the saturated measure of the ratio of the levels of cores, in milliseconds, those
/// of `task.throttle.level_calibration_ms` in the design: part of what the setting is, not a
/// setting.
const LEAST_LEVEL_CALIBRATION_MS: u64 = 5;
const MOST_LEVEL_CALIBRATION_MS: u64 = 1_000;
/// The most bytes `PROBE_LEVEL_MOST_ROOM_BYTES` may let the saturated measure reserve: 1 TiB, a
/// guard against an absurd value, past what the most of the other settings ask. At the most of
/// `PROBE_LEVEL_CALIBRATION_MS` (1 000 ms), a loop at its floor with the default
/// `PROBE_RESOLUTION_MULTIPLE` (100 steps of a clock read in whole nanoseconds, 100 ns) gives
/// 4 × 10 000 000 + 1 durations of 8 bytes a participant, about 320 MB: 1 TiB holds 3 435
/// logical processors (343 at the least `PROBE_RESOLUTION_MULTIPLE`, 10). Part of what the
/// setting is, not a setting.
const MOST_LEVEL_ROOM_BYTES: u64 = 1 << 40;
/// The most tasks of a frame of C5 (`C5_TASKS`): 2^31, the most capacity of a queue of `st3`,
/// which panics past it (read in its source). Part of what the setting is, not a setting.
const MOST_C5_TASKS: u64 = 1 << 31;
/// The fewest: 16. A series that filled its room keeps at least half of it after a fold, and
/// loses at most its last packet, not full: under 1/(room/2 + 1) of the series, under a ninth at
/// 16 (at 2, near half of it). Part of what the setting is, not a setting (README.md, « Ce qui
/// n'est pas un réglage »).
pub const LEAST_PACKET_ROOM: u64 = 16;
/// The fewest slices of Aservice (`A_SERVICE_SLICE_US`) an image's computing part holds: 2, a
/// slice at most half of it, so that a frame thread late by up to half the part still begins
/// one. A condition for the bench to be read (a longer slice, a little lateness, and no slice is
/// ever begun), not a setting (README.md, « Ce qui n'est pas un réglage »).
const LEAST_SERVICE_SLICES_PER_IMAGE: u32 = 2;

// The names of the settings written more than once, each written here once.
/// The setting `RUN`.
pub const RUN_SETTING: &str = "RUN";
/// The setting `PARTS`.
pub const PARTS_SETTING: &str = "PARTS";
/// The setting `PAUSE_BETWEEN_PARTS_S`.
pub const PAUSE_BETWEEN_PARTS_S_SETTING: &str = "PAUSE_BETWEEN_PARTS_S";
/// The setting `ORDER_SEED`.
pub const ORDER_SEED_SETTING: &str = "ORDER_SEED";
/// The setting `A_MODES`.
pub const A_MODES_SETTING: &str = "A_MODES";
/// The setting `A_THREADS`.
pub const A_THREADS_SETTING: &str = "A_THREADS";
/// The setting `A_MIX_FRAME_THREADS`.
pub const A_MIX_FRAME_THREADS_SETTING: &str = "A_MIX_FRAME_THREADS";
/// The setting `A_MIX_SERVICE_THREADS`.
pub const A_MIX_SERVICE_THREADS_SETTING: &str = "A_MIX_SERVICE_THREADS";
/// The setting `A_WARMUP_MS`.
pub const A_WARMUP_MS_SETTING: &str = "A_WARMUP_MS";
/// The setting `A_MEASURE_MS`.
pub const A_MEASURE_MS_SETTING: &str = "A_MEASURE_MS";
/// The setting `A_SLICE_US`.
pub const A_SLICE_US_SETTING: &str = "A_SLICE_US";
/// The setting `A_CHUNK`.
pub const A_CHUNK_SETTING: &str = "A_CHUNK";
/// The setting `A_INTERRUPT_FACTOR`.
pub const A_INTERRUPT_FACTOR_SETTING: &str = "A_INTERRUPT_FACTOR";
/// The setting `A_PAUSE_MS`.
pub const A_PAUSE_MS_SETTING: &str = "A_PAUSE_MS";
/// The setting `A_CALIBRATION_MS`.
pub const A_CALIBRATION_MS_SETTING: &str = "A_CALIBRATION_MS";
/// The setting `A_LEAST_SEPARATION`.
pub const A_LEAST_SEPARATION_SETTING: &str = "A_LEAST_SEPARATION";
/// The setting `A_KERNEL`.
pub const A_KERNEL_SETTING: &str = "A_KERNEL";
/// The setting `A_SATURATION_THREADS`.
pub const A_SATURATION_THREADS_SETTING: &str = "A_SATURATION_THREADS";
/// The setting `A5_BRIDLES`.
pub const A5_BRIDLES_SETTING: &str = "A5_BRIDLES";
/// The setting `E2_A_THREADS`.
pub const E2_A_THREADS_SETTING: &str = "E2_A_THREADS";
/// The setting `A_SERVICE_SERIES`.
pub const A_SERVICE_SERIES_SETTING: &str = "A_SERVICE_SERIES";
/// The setting `A_IMAGING_SHARE`.
pub const A_IMAGING_SHARE_SETTING: &str = "A_IMAGING_SHARE";
/// The setting `A_SERVICE_SLICE_US`.
pub const A_SERVICE_SLICE_US_SETTING: &str = "A_SERVICE_SLICE_US";
/// The setting `PROBE_ITERATIONS`.
pub const PROBE_ITERATIONS_SETTING: &str = "PROBE_ITERATIONS";
/// The setting `PROBE_MOST_ITERATIONS`.
pub const PROBE_MOST_ITERATIONS_SETTING: &str = "PROBE_MOST_ITERATIONS";
/// The setting `PROBE_CALIBRATION_RUNS`.
pub const PROBE_CALIBRATION_RUNS_SETTING: &str = "PROBE_CALIBRATION_RUNS";
/// The setting `PROBE_COUNT`.
pub const PROBE_COUNT_SETTING: &str = "PROBE_COUNT";
/// The setting `PROBE_INTERVAL_MS`.
pub const PROBE_INTERVAL_MS_SETTING: &str = "PROBE_INTERVAL_MS";
/// The setting `PROBE_WARM_US`.
pub const PROBE_WARM_US_SETTING: &str = "PROBE_WARM_US";
/// The setting `PROBE_CONFIRMATIONS`.
pub const PROBE_CONFIRMATIONS_SETTING: &str = "PROBE_CONFIRMATIONS";
/// The setting `PROBE_LOAD_THREADS`.
pub const PROBE_LOAD_THREADS_SETTING: &str = "PROBE_LOAD_THREADS";
/// The setting `PROBE_REFERENCE_RESULT`.
pub const PROBE_REFERENCE_RESULT_SETTING: &str = "PROBE_REFERENCE_RESULT";
/// The setting `B_PRIMITIVES`.
pub const B_PRIMITIVES_SETTING: &str = "B_PRIMITIVES";
/// The setting `B_PAIRS`.
pub const B_PAIRS_SETTING: &str = "B_PAIRS";
/// The setting `B_SLEEPS_US`.
pub const B_SLEEPS_US_SETTING: &str = "B_SLEEPS_US";
/// The setting `B_WAKES`.
pub const B_WAKES_SETTING: &str = "B_WAKES";
/// The setting `B_WARMUP_WAKES`.
pub const B_WARMUP_WAKES_SETTING: &str = "B_WARMUP_WAKES";
/// The setting `B_WAKER_SPIN_US`.
pub const B_WAKER_SPIN_US_SETTING: &str = "B_WAKER_SPIN_US";
/// The setting `B_BURST_SIZES`.
pub const B_BURST_SIZES_SETTING: &str = "B_BURST_SIZES";
/// The setting `B_BURST_ROUNDS`.
pub const B_BURST_ROUNDS_SETTING: &str = "B_BURST_ROUNDS";
/// The setting `B_BURST_WARMUP_ROUNDS`.
pub const B_BURST_WARMUP_ROUNDS_SETTING: &str = "B_BURST_WARMUP_ROUNDS";
/// The setting `B_BURST_SLEEP_US`.
pub const B_BURST_SLEEP_US_SETTING: &str = "B_BURST_SLEEP_US";
/// The setting `B4_STARTS`.
pub const B4_STARTS_SETTING: &str = "B4_STARTS";
/// The setting `B4_ROUND_TRIPS`.
pub const B4_ROUND_TRIPS_SETTING: &str = "B4_ROUND_TRIPS";
/// The setting `B4_SPREAD_FACTOR`.
pub const B4_SPREAD_FACTOR_SETTING: &str = "B4_SPREAD_FACTOR";
/// The setting `B4_FALLBACK_PERCENTILE`.
pub const B4_FALLBACK_PERCENTILE_SETTING: &str = "B4_FALLBACK_PERCENTILE";
/// The setting `B4_ASLEEP_US`.
pub const B4_ASLEEP_US_SETTING: &str = "B4_ASLEEP_US";
/// The setting `B4_LOAD_THREADS`.
pub const B4_LOAD_THREADS_SETTING: &str = "B4_LOAD_THREADS";
/// The setting `B4_LOAD_SETTLE_MS`.
pub const B4_LOAD_SETTLE_MS_SETTING: &str = "B4_LOAD_SETTLE_MS";
/// The setting `B4_LOAD_LIMIT_S`.
pub const B4_LOAD_LIMIT_S_SETTING: &str = "B4_LOAD_LIMIT_S";
/// The setting `FRAME_RATE`.
pub const FRAME_RATE_SETTING: &str = "FRAME_RATE";
/// The setting `C_SIZES`.
pub const C_SIZES_SETTING: &str = "C_SIZES";
/// The setting `C_FRAMES`.
pub const C_FRAMES_SETTING: &str = "C_FRAMES";
/// The setting `C_WARMUP_FRAMES`.
pub const C_WARMUP_FRAMES_SETTING: &str = "C_WARMUP_FRAMES";
/// The setting `C_STEALERS`.
pub const C_STEALERS_SETTING: &str = "C_STEALERS";
/// The setting `C_PRODUCERS`.
pub const C_PRODUCERS_SETTING: &str = "C_PRODUCERS";
/// The setting `C_CONSUMERS`.
pub const C_CONSUMERS_SETTING: &str = "C_CONSUMERS";
/// The setting `C_ITEMS`.
pub const C_ITEMS_SETTING: &str = "C_ITEMS";
/// The setting `C_CAPACITY`.
pub const C_CAPACITY_SETTING: &str = "C_CAPACITY";
/// The setting `C_PACKET_ITEMS`.
pub const C_PACKET_ITEMS_SETTING: &str = "C_PACKET_ITEMS";
/// The setting `C_PACKET_OPS`.
pub const C_PACKET_OPS_SETTING: &str = "C_PACKET_OPS";
/// The setting `C_PACKET_ROOM`.
pub const C_PACKET_ROOM_SETTING: &str = "C_PACKET_ROOM";
/// The setting `C45_QUEUES`.
pub const C45_QUEUES_SETTING: &str = "C45_QUEUES";
/// The setting `C45_PARTICIPANTS`.
pub const C45_PARTICIPANTS_SETTING: &str = "C45_PARTICIPANTS";
/// Fixed (limit of a library): the most blocks of a range of C4, the most entries a queue of `st3`
/// holds (it stops the program past 2^31).
const MOST_BLOCKS: u64 = 1 << 31;
/// The setting `C4_BLOCKS`.
pub const C4_BLOCKS_SETTING: &str = "C4_BLOCKS";
/// The setting `C4_FRAMES`.
pub const C4_FRAMES_SETTING: &str = "C4_FRAMES";
/// The setting `C4_WARMUP_FRAMES`.
pub const C4_WARMUP_FRAMES_SETTING: &str = "C4_WARMUP_FRAMES";
/// The setting `C5_TASKS`.
pub const C5_TASKS_SETTING: &str = "C5_TASKS";
/// The setting `C5_FRAMES`.
pub const C5_FRAMES_SETTING: &str = "C5_FRAMES";
/// The setting `C5_WARMUP_FRAMES`.
pub const C5_WARMUP_FRAMES_SETTING: &str = "C5_WARMUP_FRAMES";
/// The setting `D_THREADS`.
pub const D_THREADS_SETTING: &str = "D_THREADS";
/// The setting `D_CANDIDATES`.
pub const D_CANDIDATES_SETTING: &str = "D_CANDIDATES";
/// The setting `D_LOADS`.
pub const D_LOADS_SETTING: &str = "D_LOADS";
/// The setting `D_CHUNKS`.
pub const D_CHUNKS_SETTING: &str = "D_CHUNKS";
/// The setting `D_SHAPE`.
pub const D_SHAPE_SETTING: &str = "D_SHAPE";
/// The setting `D_FRAMES`.
pub const D_FRAMES_SETTING: &str = "D_FRAMES";
/// The setting `D_WARMUP_FRAMES`.
pub const D_WARMUP_FRAMES_SETTING: &str = "D_WARMUP_FRAMES";
/// The setting `D_POSE_PASSES`.
pub const D_POSE_PASSES_SETTING: &str = "D_POSE_PASSES";
/// The setting `D_SETTLE_MS`.
pub const D_SETTLE_MS_SETTING: &str = "D_SETTLE_MS";
/// The setting `D_PAUSE_MS`.
pub const D_PAUSE_MS_SETTING: &str = "D_PAUSE_MS";
/// The setting `D2ND_CANDIDATES`.
pub const D2ND_CANDIDATES_SETTING: &str = "D2ND_CANDIDATES";
/// The setting `D2ND_THREADS`.
pub const D2ND_THREADS_SETTING: &str = "D2ND_THREADS";
/// The setting `E_READS`.
pub const E_READS_SETTING: &str = "E_READS";
/// The setting `E_BATCH_READS`.
pub const E_BATCH_READS_SETTING: &str = "E_BATCH_READS";
/// The setting `F_REPEATS`.
pub const F_REPEATS_SETTING: &str = "F_REPEATS";
/// The setting `E2_MAIN_RESULT`.
pub const E2_MAIN_RESULT_SETTING: &str = "E2_MAIN_RESULT";

const SETTINGS: [Setting; 95] = [
    s(RUN_SETTING, DERIVED, DERIVED, Kind::Name(&RUN_NAMES)),
    s(PARTS_SETTING, MAIN_PARTS, MAIN_PARTS, Kind::Names(&PARTS)),
    s(PAUSE_BETWEEN_PARTS_S_SETTING, "10", "0", Kind::Whole(0)),
    s(ORDER_SEED_SETTING, DERIVED, DERIVED, Kind::Seed),
    // A
    s(
        A_MODES_SETTING,
        A_MODES_DEFAULT,
        A_MODES_DEFAULT,
        Kind::Names(&MODES),
    ),
    s(A_THREADS_SETTING, "1,4,8,12,16", "1,4,8", Kind::Wholes(1)),
    s(A_MIX_FRAME_THREADS_SETTING, "8", "2", Kind::Whole(1)),
    s(A_MIX_SERVICE_THREADS_SETTING, "4", "1", Kind::Whole(1)),
    s(A_WARMUP_MS_SETTING, "2000", "20", Kind::Whole(0)),
    s(A_MEASURE_MS_SETTING, "10000", "100", Kind::Whole(1)),
    s(A_SLICE_US_SETTING, "200", "200", Kind::Whole(1)),
    s(A_CHUNK_SETTING, "256", "256", Kind::Whole(1)),
    s(A_INTERRUPT_FACTOR_SETTING, "2", "2", Kind::Real(1.0, 1e6)),
    s(A_PAUSE_MS_SETTING, "1000", "10", Kind::Whole(0)),
    s(A_CALIBRATION_MS_SETTING, "5000", "100", Kind::Whole(1)),
    s(
        A_LEAST_SEPARATION_SETTING,
        "1.5",
        "1.5",
        Kind::Real(1.0, 1e6),
    ),
    s(
        A_KERNEL_SETTING,
        DERIVED,
        DERIVED,
        Kind::Names(&[DERIVED, fields::CHAIN, fields::THROUGHPUT]),
    ),
    s(
        A_SATURATION_THREADS_SETTING,
        DERIVED,
        DERIVED,
        Kind::WholeOrAuto(0),
    ),
    s(
        A5_BRIDLES_SETTING,
        "background,utility",
        "background,utility",
        Kind::Names(&BRIDLES),
    ),
    s(E2_A_THREADS_SETTING, "8", "2", Kind::Whole(1)),
    // Aservice: the frame threads compute images at FRAME_RATE, this share of each period
    s(
        A_SERVICE_SERIES_SETTING,
        A_SERVICE_SERIES_DEFAULT,
        A_SERVICE_SERIES_DEFAULT,
        Kind::Names(&SERVICE_SERIES),
    ),
    s(
        A_IMAGING_SHARE_SETTING,
        "0.5",
        "0.5",
        Kind::Real(0.01, 0.99),
    ),
    // The slice of Aservice's frame and service threads, at most half an image's computing part.
    s(A_SERVICE_SLICE_US_SETTING, "200", "200", Kind::Whole(1)),
    // The speed probe against a bridled process (Aprobe, A5, A5start, E2), its bounds those of
    // the design (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `task.throttle.*`): the loop from 256 iterations, doubled up
    // to the declared most, 1 048 576
    s(
        PROBE_ITERATIONS_SETTING,
        "256",
        "256",
        Kind::WholeIn(LEAST_PROBE_ITERATIONS, MOST_PROBE_ITERATIONS),
    ),
    s(
        PROBE_MOST_ITERATIONS_SETTING,
        "1048576",
        "1048576",
        Kind::WholeIn(LEAST_PROBE_ITERATIONS, MOST_PROBE_ITERATIONS),
    ),
    s(
        RESOLUTION_MULTIPLE_SETTING,
        "100",
        "100",
        Kind::Real(10.0, 10_000.0),
    ),
    s(PROBE_CALIBRATION_RUNS_SETTING, "16", "5", Kind::Whole(1)),
    s(PROBE_COUNT_SETTING, "1000", "30", Kind::Whole(1)),
    s(PROBE_INTERVAL_MS_SETTING, "2", "1", Kind::Whole(0)),
    s(PROBE_WARM_US_SETTING, "1000", "1000", Kind::Whole(0)),
    s(PROBE_CONFIRMATIONS_SETTING, "3", "3", Kind::Whole(1)),
    s(LEVELS_MARGIN_SETTING, "0.25", "0.25", Kind::Real(0.1, 4.0)),
    // The saturated measure of the ratio of the levels of cores, with the probe's loop: its
    // duration, bounded as the design bounds `task.throttle.level_calibration_ms`
    s(
        crate::probe_options::LEVEL_CALIBRATION_SETTING,
        "20",
        "20",
        Kind::WholeIn(LEAST_LEVEL_CALIBRATION_MS, MOST_LEVEL_CALIBRATION_MS),
    ),
    // The fewest durations a participant of that measure keeps for its median to set the
    // duration an interrupted loop is told against
    s(
        crate::probe_options::LEVEL_LEAST_DURATIONS_SETTING,
        "64",
        "64",
        Kind::Whole(1),
    ),
    // The most bytes the rooms of its participants take together: past it, refused (64 MiB)
    s(
        crate::probe_options::LEVEL_MOST_ROOM_BYTES_SETTING,
        "67108864",
        "67108864",
        Kind::WholeIn(1, MOST_LEVEL_ROOM_BYTES),
    ),
    // Aprobe of the calm run only: so many measures at PROBE_LEVEL_CALIBRATION_MS, then a long
    // one, compared by a variant of the common rule, with the clock's margin (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    // §3.25 point 3); 5, the fewest odd
    // count whose quartiles are values observed, for about 4.1 s (4 pauses and 5 × 20 ms)
    s(LEVEL_STARTS_SETTING, "5", "5", Kind::WholeIn(2, 1_000)),
    // At most ten minutes of every core busy: past it, the comparison would weigh on the run
    s(
        LEVEL_LONG_CALIBRATION_SETTING,
        "10000",
        "2000",
        Kind::WholeIn(1, 600_000),
    ),
    // The pause between two starts, the machine back to rest (as A_PAUSE_MS between two series)
    s(
        LEVEL_START_PAUSE_SETTING,
        "1000",
        "10",
        Kind::WholeIn(0, 60_000),
    ),
    s(
        PROBE_LOAD_THREADS_SETTING,
        DERIVED,
        DERIVED,
        Kind::WholeOrAuto(1),
    ),
    s(
        PROBE_REFERENCE_RESULT_SETTING,
        crate::CALM_OUTPUT,
        crate::CALM_OUTPUT,
        Kind::Path,
    ),
    // B
    s(
        B_PRIMITIVES_SETTING,
        "std-park,parker,spin",
        "std-park,parker,spin",
        Kind::Names(&[fields::STD_PARK, fields::PARKER, fields::SPIN]),
    ),
    s(
        B_PAIRS_SETTING,
        B_PAIRS_DEFAULT,
        B_PAIRS_DEFAULT,
        Kind::Names(&PAIRS),
    ),
    s(
        B_SLEEPS_US_SETTING,
        "50,1000,16000,200000",
        "50,1000,16000",
        Kind::Wholes(1),
    ),
    s(
        B_WAKES_SETTING,
        "100000,20000,1250,100",
        "1000,1000,10",
        Kind::Wholes(1),
    ),
    s(
        B_WARMUP_WAKES_SETTING,
        "100,100,10,5",
        "5,5,2",
        Kind::Wholes(1),
    ),
    s(B_WAKER_SPIN_US_SETTING, "1000", "1000", Kind::Whole(0)),
    s(B_BURST_SIZES_SETTING, "1,2,4,7", "1,7", Kind::Wholes(1)),
    s(B_BURST_ROUNDS_SETTING, "5000", "50", Kind::Whole(1)),
    s(B_BURST_WARMUP_ROUNDS_SETTING, "100", "5", Kind::Whole(1)),
    s(B_BURST_SLEEP_US_SETTING, "1000", "1000", Kind::Whole(1)),
    // B4
    s(B4_STARTS_SETTING, "30", "2", Kind::Whole(1)),
    s(
        B4_ROUND_TRIPS_SETTING,
        "200,400",
        "200,400",
        Kind::WholesOnce(1),
    ),
    s(B4_SPREAD_FACTOR_SETTING, "4", "4", Kind::Real(1.0, 1e6)),
    s(
        B4_FALLBACK_PERCENTILE_SETTING,
        "10",
        "10",
        Kind::Real(0.0, 100.0),
    ),
    s(B4_ASLEEP_US_SETTING, "50", "50", Kind::Whole(1)),
    s(
        B4_LOAD_THREADS_SETTING,
        DERIVED,
        DERIVED,
        Kind::WholeOrAuto(1),
    ),
    s(B4_LOAD_SETTLE_MS_SETTING, "1000", "100", Kind::Whole(0)),
    s(B4_LOAD_LIMIT_S_SETTING, "600", "60", Kind::Whole(1)),
    s(FRAME_RATE_SETTING, "120", "120", Kind::Real(1.0, 1e4)),
    s(SPIN_FRACTION_SETTING, "256", "256", Kind::Real(1.0, 1e9)),
    // C
    s(
        C_SIZES_SETTING,
        "32,64,200,1000",
        "32,64,200,1000",
        Kind::Wholes(1),
    ),
    s(C_FRAMES_SETTING, "10000", "200", Kind::Whole(1)),
    s(C_WARMUP_FRAMES_SETTING, "100", "10", Kind::Whole(0)),
    s(C_STEALERS_SETTING, "7", "7", Kind::Whole(0)),
    s(C_PRODUCERS_SETTING, "1,4,12", "1,4,12", Kind::Wholes(1)),
    s(C_CONSUMERS_SETTING, "8", "8", Kind::Whole(1)),
    s(C_ITEMS_SETTING, "1200000", "12000", Kind::Whole(1)),
    s(C_CAPACITY_SETTING, "1024", "1024", Kind::Whole(1)),
    s(C_PACKET_ITEMS_SETTING, "1000", "1000", Kind::Whole(1)),
    s(C_PACKET_OPS_SETTING, "1000", "100", Kind::Whole(1)),
    s(
        C_PACKET_ROOM_SETTING,
        "1024",
        "64",
        Kind::EvenIn(LEAST_PACKET_ROOM, MOST_PACKET_ROOM),
    ),
    // C4 and C5
    s(
        C45_QUEUES_SETTING,
        "crossbeam-deque,st3",
        "crossbeam-deque,st3",
        Kind::Names(&QUEUES),
    ),
    s(
        C45_PARTICIPANTS_SETTING,
        "1,2,4,fast,all",
        "1,2,4,fast,all",
        Kind::Counts,
    ),
    s(
        C4_BLOCKS_SETTING,
        "64,1024",
        "64,1024",
        Kind::WholesIn(1, MOST_BLOCKS),
    ),
    s(C4_FRAMES_SETTING, "1000", "20", Kind::Whole(2)),
    s(C4_WARMUP_FRAMES_SETTING, "100", "3", Kind::Whole(0)),
    s(
        C5_TASKS_SETTING,
        "1048576",
        "16384",
        Kind::WholeIn(1, MOST_C5_TASKS),
    ),
    s(C5_FRAMES_SETTING, "100", "4", Kind::Whole(2)),
    s(C5_WARMUP_FRAMES_SETTING, "10", "1", Kind::Whole(0)),
    // D
    s(D_THREADS_SETTING, "1,2,4,8,12", "1,2", Kind::Wholes(1)),
    s(
        D_CANDIDATES_SETTING,
        D_CANDIDATES_DEFAULT,
        D_CANDIDATES_DEFAULT,
        Kind::Names(D_CANDIDATES),
    ),
    s(
        D_LOADS_SETTING,
        "D1,D2,D3,D4",
        "D1,D2,D3,D4",
        Kind::Names(&LOADS),
    ),
    s(D_CHUNKS_SETTING, "1024", "64", Kind::Whole(1)),
    s(
        D_SHAPE_SETTING,
        "256,16,1,8,25",
        "256,16,1,8,25",
        Kind::Wholes(1),
    ),
    s(D_FRAMES_SETTING, "1000", "20", Kind::Whole(1)),
    s(D_WARMUP_FRAMES_SETTING, "100", "3", Kind::Whole(0)),
    s(D_POSE_PASSES_SETTING, "100", "100", Kind::Whole(1)),
    s(D_SETTLE_MS_SETTING, "100", "100", Kind::Whole(0)),
    s(D_PAUSE_MS_SETTING, "8", "8", Kind::Whole(0)),
    // D2nd: the other settings of D are its own too
    s(
        D2ND_CANDIDATES_SETTING,
        D2ND_CANDIDATES_DEFAULT,
        D2ND_CANDIDATES_DEFAULT,
        Kind::Names(&CANDIDATES),
    ),
    s(
        D2ND_THREADS_SETTING,
        "1,2,4,fast,all",
        "1,2,fast",
        Kind::Counts,
    ),
    // E and F
    s(E_READS_SETTING, "1000,10", "20,2", Kind::Wholes(1)),
    s(E_BATCH_READS_SETTING, "100", "100", Kind::Whole(1)),
    s(F_REPEATS_SETTING, "5", "1", Kind::Whole(1)),
    s(
        E2_MAIN_RESULT_SETTING,
        crate::MAIN_OUTPUT,
        crate::MAIN_OUTPUT,
        Kind::Path,
    ),
];

const fn s(name: &'static str, measure: &'static str, trial: &'static str, kind: Kind) -> Setting {
    Setting {
        name,
        measure,
        trial,
        kind,
    }
}

/// Every setting, in the order of README.md.
pub fn all() -> impl Iterator<Item = &'static Setting> {
    SETTINGS.iter()
}

/// The settings as read: the text of each (its default when unset), already checked.
pub struct Params {
    values: BTreeMap<&'static str, String>,
    /// The settings given by the environment, as given.
    pub given: Map<String, Value>,
}

impl Params {
    /// The text of `name`.
    pub fn text(&self, name: &str) -> &str {
        self.values.get(name).map_or("", String::as_str)
    }

    /// The whole number `name` (checked when read): refused, named, when it is not one, which
    /// only a setting read as another kind than it was checked as does.
    pub fn whole(&self, name: &str) -> Result<u64, Stop> {
        Self::number(name, self.text(name))
    }

    /// The whole numbers of `name`, in the order given, each refused as [`Params::whole`].
    pub fn wholes(&self, name: &str) -> Result<Vec<u64>, Stop> {
        list_items(self.text(name))
            .map(|item| Self::number(name, item))
            .collect()
    }

    /// The real number `name`, refused as [`Params::whole`].
    pub fn real(&self, name: &str) -> Result<f64, Stop> {
        Self::number(name, self.text(name))
    }

    /// `text`, a number of the setting `name`, or the refusal that names both.
    fn number<T: std::str::FromStr>(name: &str, text: &str) -> Result<T, Stop> {
        text.trim().parse().map_err(|_| {
            Stop::Failed(format!(
                "{PREFIX}{name}: '{text}' is not the number the bench reads there"
            ))
        })
    }

    /// The names of `name`.
    pub fn names(&self, name: &str) -> Vec<&str> {
        split_names(self.text(name)).collect()
    }

    pub fn has_part(&self, part: &str) -> bool {
        self.names(PARTS_SETTING).contains(&part)
    }

    /// The period of an image at `FRAME_RATE`, in whole µs: the one handed to the probe, whose
    /// computing part (× `A_IMAGING_SHARE`) bounds a slice of Aservice.
    pub fn image_period_us(&self) -> Result<f64, Stop> {
        Ok((1e6 / self.real(FRAME_RATE_SETTING)?).round())
    }

    /// The run: the one named by `RUN`; `auto`, the one the parts say (E2 alone, the low power
    /// mode; the parts of the second pass alone, the second pass; otherwise the main measure).
    pub fn run(&self) -> Run {
        if let Some((run, _)) = named_run(self.text(RUN_SETTING)) {
            return run;
        }
        let parts = self.names(PARTS_SETTING);
        if parts == ["E2"] {
            Run::LowPower
        } else if only_second_pass(&parts) {
            Run::SecondPass
        } else {
            Run::Main
        }
    }

    /// Every setting as the result writes it.
    pub fn to_json(&self) -> Value {
        let values: Map<String, Value> = self
            .values
            .iter()
            .map(|(k, v)| (format!("{PREFIX}{k}"), json!(v)))
            .collect();
        json!({ "effective": values, "given": self.given })
    }
}

/// Reads every setting from the environment.
pub fn read(trial: bool) -> Result<Params, Stop> {
    read_in(trial, &setting_text)
}

/// The names of a list separated by commas, trimmed, the empty ones left out.
fn split_names(text: &str) -> impl Iterator<Item = &str> {
    list_items(text).filter(|n| !n.is_empty())
}

/// [`read`], from `lookup`.
pub fn read_in(
    trial: bool,
    lookup: &dyn Fn(&str) -> Result<Option<String>, Stop>,
) -> Result<Params, Stop> {
    let mut values = BTreeMap::new();
    let mut given = Map::new();
    for setting in all() {
        let variable = format!("{PREFIX}{}", setting.name);
        let text = match lookup(&variable)? {
            Some(text) => {
                given.insert(variable.clone(), json!(text));
                if matches!(
                    setting.kind,
                    Kind::Wholes(_) | Kind::WholesOnce(_) | Kind::WholesIn(..)
                ) {
                    let default = if trial {
                        setting.trial
                    } else {
                        setting.measure
                    };
                    bench_runner::list_text(&variable, Some(text), default)
                } else {
                    text
                }
            }
            None if trial => setting.trial.to_owned(),
            None => setting.measure.to_owned(),
        };
        let text = check(&variable, setting.kind, text.trim())?;
        values.insert(setting.name, text);
    }
    // A run named takes its own defaults, and its own parts, where they are not given.
    if let Some((run, parts)) = values.get(RUN_SETTING).and_then(|r| named_run(r.as_str())) {
        let unset = |name: &str| !given.contains_key(&format!("{PREFIX}{name}"));
        for (_, name, value) in RUN_DEFAULTS.iter().filter(|(r, _, _)| *r == run) {
            if unset(name) {
                values.insert(name, (*value).to_owned());
            }
        }
        if unset(PARTS_SETTING) {
            values.insert(PARTS_SETTING, parts.to_owned());
        }
    }
    let params = Params { values, given };
    coherent(&params)?;
    if !trial {
        holds_what_the_rules_read(&params)?;
        run_whole(&params)?;
    }
    Ok(params)
}

/// Whether every part asked is one of the second pass: such a run writes a result of its own.
fn only_second_pass(parts: &[&str]) -> bool {
    !parts.is_empty() && parts.iter().all(|p| SECOND_PASS.contains(p))
}

/// The parts of `run`.
pub fn parts_of(run: Run) -> &'static str {
    RUNS.iter()
        .find(|(r, _, _)| *r == run)
        .map_or("", |(_, _, parts)| parts)
}

/// A measure of a run named, or of a run other than the main one, runs its parts, all of them and
/// no other: its result and the command it writes are those of its parts (a trial may run fewer).
/// The main run left to `auto` keeps the parts asked.
fn run_whole(p: &Params) -> Result<(), Stop> {
    let run = p.run();
    if run == Run::Main && p.text(RUN_SETTING) == DERIVED {
        return Ok(());
    }
    let parts = p.names(PARTS_SETTING);
    let own: Vec<&str> = split_names(parts_of(run)).collect();
    if parts != own {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PARTS_SETTING}: a measure of this run ({PREFIX}{RUN_SETTING}) runs {} (a trial may run fewer)",
            own.join(bench_runner::LIST_SEPARATOR)
        )));
    }
    Ok(())
}

/// `text` checked against `kind`, normalised (`auto` resolved).
fn check(variable: &str, kind: Kind, text: &str) -> Result<String, Stop> {
    let bad = |why: String| Stop::Usage(format!("{variable}: {why}, not '{text}'"));
    let whole = |item: &str, least: u64| -> Result<u64, Stop> {
        let value: u64 = item
            .trim()
            .parse()
            .map_err(|_| bad("a whole number is expected".into()))?;
        if value < least {
            return Err(bad(format!("each value must be at least {least}")));
        }
        Ok(value)
    };
    let names = |known: &[&str]| -> Result<String, Stop> {
        let list: Vec<&str> = split_names(text).collect();
        if list.is_empty() {
            return Err(bad("at least one name is expected".into()));
        }
        for name in &list {
            if !known.contains(name) {
                return Err(bad(format!(
                    "names among {} are expected",
                    known.join(", ")
                )));
            }
        }
        Ok(list.join(bench_runner::LIST_SEPARATOR))
    };
    match kind {
        Kind::Whole(least) => Ok(whole(text, least)?.to_string()),
        Kind::EvenIn(least, most) => match text.parse::<u64>() {
            Ok(value) if (least..=most).contains(&value) && value.is_multiple_of(2) => {
                Ok(value.to_string())
            }
            _ => Err(bad(format!(
                "an even number from {least} to {most} is expected"
            ))),
        },
        Kind::WholeIn(least, most) => {
            let value = whole(text, least)?;
            if value > most {
                return Err(bad(format!(
                    "a whole number from {least} to {most} is expected"
                )));
            }
            Ok(value.to_string())
        }
        // In the order given, a number given twice kept twice (`B_WARMUP_WAKES`).
        Kind::Wholes(least) => Ok(bench_runner::joined(
            &bench_runner::listed_wholes_from(variable, text, least)?,
            bench_runner::LIST_SEPARATOR,
        )),
        Kind::WholesOnce(least) => Ok(bench_runner::joined(
            &bench_runner::wholes_from(variable, text, least)?,
            bench_runner::LIST_SEPARATOR,
        )),
        Kind::WholesIn(least, most) => {
            let list = bench_runner::listed_wholes_from(variable, text, least)?;
            if let Some(past) = list.iter().find(|&&value| value > most) {
                return Err(bad(format!("{past} is above {most}")));
            }
            Ok(bench_runner::joined(&list, bench_runner::LIST_SEPARATOR))
        }
        Kind::Real(least, most) => {
            let value: f64 = text
                .parse()
                .map_err(|_| bad("a number is expected".into()))?;
            if !(least..=most).contains(&value) {
                return Err(bad(format!("a number from {least} to {most} is expected")));
            }
            Ok(value.to_string())
        }
        Kind::Names(known) => names(known),
        Kind::Name(known) => match text.trim() {
            name if known.contains(&name) => Ok(name.to_owned()),
            _ => Err(bad(format!(
                "one name among {} is expected",
                known.join(", ")
            ))),
        },
        Kind::WholeOrAuto(least) => {
            if text == DERIVED {
                let threads = bench_runner::pair::units_or_one();
                return Ok(threads.to_string());
            }
            Ok(whole(text, least)?.to_string())
        }
        Kind::Seed => {
            if text == DERIVED {
                // The clock: any number will do, the result writes it.
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| crate::count::to_u64(d.as_nanos()));
                return Ok(now.to_string());
            }
            Ok(whole(text, 0)?.to_string())
        }
        Kind::Path => {
            if text.is_empty() {
                return Err(bad("a path is expected".into()));
            }
            Ok(text.to_owned())
        }
        Kind::Counts => {
            let list = list_items(text)
                .map(|item| {
                    if COUNT_WORDS.contains(&item) {
                        return Ok(item.to_owned());
                    }
                    whole(item, 1).map(|v| v.to_string()).map_err(|_| {
                        bad(format!(
                            "whole numbers from 1, '{}' or '{}' are expected",
                            COUNT_WORDS[0], COUNT_WORDS[1]
                        ))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list.join(bench_runner::LIST_SEPARATOR))
        }
    }
}

/// What a setting alone cannot check.
fn coherent(p: &Params) -> Result<(), Stop> {
    let parts = p.names(PARTS_SETTING);
    let places: Vec<Option<usize>> = parts
        .iter()
        .map(|part| PARTS.iter().position(|known| known == part))
        .collect();
    if places.windows(2).any(|w| w[0] >= w[1]) {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PARTS_SETTING}: each part once, in the order {}",
            PARTS.join(bench_runner::LIST_SEPARATOR)
        )));
    }
    if parts.contains(&"E2") && parts.len() > 1 {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PARTS_SETTING}: E2 runs alone, the low power mode on (README.md, « Partie E »)"
        )));
    }
    for needs_a in ["A5", "Aservice"] {
        if parts.contains(&needs_a) && !parts.contains(&"A") {
            return Err(Stop::Usage(format!(
                "{PREFIX}{PARTS_SETTING}: {needs_a} needs A in the same run (its reference speeds)"
            )));
        }
    }
    if parts.contains(&"A5start") && parts.len() > 1 {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PARTS_SETTING}: A5start runs alone, in a launch the maintainer bridles (README.md, « Remesures »)"
        )));
    }
    let run = p.run();
    let bridled = matches!(run, Run::BridledUtility | Run::BridledBackground);
    if bridled != parts.contains(&"A5start") {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PARTS_SETTING}: A5start runs in a bridled run, and a bridled run runs A5start ({PREFIX}{RUN_SETTING}=bridled-utility or bridled-background)"
        )));
    }
    if matches!(run, Run::LowPower | Run::LowPowerOnMains) != parts.contains(&"E2") {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PARTS_SETTING}: E2 runs in a run of the low power mode, and such a run runs E2"
        )));
    }
    // An image's computing part holds at least LEAST_SERVICE_SLICES_PER_IMAGE slices of Aservice.
    let most_slice_us = p.image_period_us()? * p.real(A_IMAGING_SHARE_SETTING)?
        / f64::from(LEAST_SERVICE_SLICES_PER_IMAGE);
    if p.has_part("Aservice") && p.whole(A_SERVICE_SLICE_US_SETTING)? as f64 > most_slice_us {
        return Err(Stop::Usage(format!(
            "{PREFIX}{A_SERVICE_SLICE_US_SETTING} must be at most the part of an image that computes in Aservice divided by {LEAST_SERVICE_SLICES_PER_IMAGE} ({most_slice_us:.0} µs: {PREFIX}{FRAME_RATE_SETTING} and {PREFIX}{A_IMAGING_SHARE_SETTING}); longer, a little lateness and no slice is ever begun"
        )));
    }
    if p.whole(PROBE_MOST_ITERATIONS_SETTING)? < p.whole(PROBE_ITERATIONS_SETTING)? {
        return Err(Stop::Usage(format!(
            "{PREFIX}{PROBE_MOST_ITERATIONS_SETTING} must be at least {PREFIX}{PROBE_ITERATIONS_SETTING}: the calibration starts at the length declared"
        )));
    }
    // The comparison is played by Aprobe of the calm run only: only there is it checked.
    if p.run() == Run::Calm
        && p.has_part("Aprobe")
        && p.whole(LEVEL_LONG_CALIBRATION_SETTING)?
            <= p.whole(crate::probe_options::LEVEL_CALIBRATION_SETTING)?
    {
        return Err(Stop::Usage(format!(
            "{PREFIX}{LEVEL_LONG_CALIBRATION_SETTING} must be longer than {PREFIX}{}: the long measure is what the short ones are compared to",
            crate::probe_options::LEVEL_CALIBRATION_SETTING
        )));
    }
    if p.real(A_INTERRUPT_FACTOR_SETTING)? <= 1.0 {
        return Err(Stop::Usage(format!(
            "{PREFIX}{A_INTERRUPT_FACTOR_SETTING} must be above 1: at 1, a slice of the asked duration is interrupted"
        )));
    }
    if p.whole(B4_LOAD_LIMIT_S_SETTING)?.saturating_mul(1_000)
        <= p.whole(B4_LOAD_SETTLE_MS_SETTING)?
    {
        return Err(Stop::Usage(format!(
            "{PREFIX}{B4_LOAD_LIMIT_S_SETTING} must outlast {PREFIX}{B4_LOAD_SETTLE_MS_SETTING}: the load would end before the starts it loads"
        )));
    }
    if p.names(A_KERNEL_SETTING).len() != 1 {
        return Err(Stop::Usage(format!(
            "{PREFIX}{A_KERNEL_SETTING}: one name is expected"
        )));
    }
    let sleeps = p.wholes(B_SLEEPS_US_SETTING)?.len();
    if p.wholes(B_WAKES_SETTING)?.len() != sleeps
        || p.wholes(B_WARMUP_WAKES_SETTING)?.len() != sleeps
    {
        return Err(Stop::Usage(format!(
            "{PREFIX}{B_SLEEPS_US_SETTING}, {PREFIX}{B_WAKES_SETTING} and {PREFIX}{B_WARMUP_WAKES_SETTING} must have as many items"
        )));
    }
    if p.wholes(D_SHAPE_SETTING)?.len() != 5 {
        return Err(Stop::Usage(format!(
            "{PREFIX}{D_SHAPE_SETTING}: five numbers are expected (elements per chunk, multiply-adds per element, chunks per leaf, chains, tasks per chain)"
        )));
    }
    // When C runs, every size of C1 keeps at least one full packet of frames: the smallest size
    // has the longest packet.
    if p.has_part("C")
        && let Some(least) = p.wholes(C_SIZES_SETTING)?.into_iter().min()
    {
        let packet_items = p.whole(C_PACKET_ITEMS_SETTING)?;
        let packet_frames = packet_items.div_ceil(least);
        if p.whole(C_FRAMES_SETTING)? < packet_frames {
            return Err(Stop::Usage(format!(
                "{PREFIX}{C_FRAMES_SETTING} must hold at least one packet of frames at every size: {packet_frames} frames at {least} items and {PREFIX}{C_PACKET_ITEMS_SETTING} = {packet_items}"
            )));
        }
    }
    // When C runs, every producer of C2 and C3 fills at least one packet of pushes (the most
    // producers have the smallest share), and every consumer one of pops, on its share of the
    // items taken (they take them as they come: the share is what each takes on average).
    if p.has_part("C") {
        let (items, packet_ops) = (p.whole(C_ITEMS_SETTING)?, p.whole(C_PACKET_OPS_SETTING)?);
        let most_producers = p.wholes(C_PRODUCERS_SETTING)?.into_iter().max();
        let consumers = Some(p.whole(C_CONSUMERS_SETTING)?);
        for (count, role) in [(most_producers, "producer"), (consumers, "consumer")] {
            if let Some(count) = count
                && packet_ops > items / count
            {
                let share = items / count;
                return Err(Stop::Usage(format!(
                    "{PREFIX}{C_PACKET_OPS_SETTING} must be at most the share of a {role} of C2 and C3: {share} items at {count} {role}s and {PREFIX}{C_ITEMS_SETTING} = {items}, not {packet_ops}"
                )));
            }
        }
    }
    if p.wholes(E_READS_SETTING)?.len() != 2 {
        return Err(Stop::Usage(format!(
            "{PREFIX}{E_READS_SETTING}: two numbers are expected (reads kept, reads of warm-up)"
        )));
    }
    Ok(())
}

/// What the rules read (`rules.rs`), that the settings of a measure must hold: the setting, the
/// part that reads it, and the items it must contain.
fn read_by_the_rules() -> Vec<(&'static str, &'static str, Vec<String>)> {
    let numbers = |list: &[u64]| list.iter().map(u64::to_string).collect::<Vec<_>>();
    let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let mut sleeps = rules::PRIMITIVE_SLEEPS_US.to_vec();
    sleeps.extend([
        rules::ROTATION_CAP_SLEEP_US,
        rules::CALIBRATION_SLEEP_US,
        rules::CALIBRATION_SIDE_SLEEP_US,
    ]);
    // Several rules read the same sleep: each named once.
    sleeps.sort_unstable();
    sleeps.dedup();
    vec![
        (
            A_THREADS_SETTING,
            "A",
            numbers(&[rules::AT_THREADS, rules::ORIENTATION_THREADS]),
        ),
        (A_MODES_SETTING, "A", names(&rules::MODES_READ)),
        (
            A_MIX_FRAME_THREADS_SETTING,
            "A",
            numbers(&[rules::MIX_FRAME_THREADS]),
        ),
        (
            A_MIX_SERVICE_THREADS_SETTING,
            "A",
            numbers(&[rules::MIX_SERVICE_THREADS]),
        ),
        (B_PRIMITIVES_SETTING, "B", names(&[rules::B1])),
        (B_PAIRS_SETTING, "B", names(&PAIRS)),
        (B_SLEEPS_US_SETTING, "B", numbers(&sleeps)),
        (
            B_BURST_SIZES_SETTING,
            "B",
            numbers(&[rules::CHAIN_SLEEPERS]),
        ),
        (
            B4_ROUND_TRIPS_SETTING,
            "B4",
            numbers(&rules::CALIBRATION_ROUND_TRIPS),
        ),
        // The short sleep of B4 is read against B1 asleep as long.
        (
            B4_ASLEEP_US_SETTING,
            "B4",
            numbers(&[rules::CALIBRATION_SLEEP_US]),
        ),
        (C_SIZES_SETTING, "C", numbers(&rules::C1_RULE_SIZES)),
        (C_PRODUCERS_SETTING, "C", numbers(&[rules::C3_PRODUCERS])),
        (D_THREADS_SETTING, "D", numbers(&[rules::AT_THREADS])),
        (D_CANDIDATES_SETTING, "D", names(&[fields::SEQUENTIAL])),
        (D_LOADS_SETTING, "D", names(&LOADS)),
        (A_SERVICE_SERIES_SETTING, "Aservice", names(&SERVICE_SERIES)),
        (
            A_MIX_FRAME_THREADS_SETTING,
            "Aservice",
            numbers(&[rules::MIX_FRAME_THREADS]),
        ),
        (
            A_MIX_SERVICE_THREADS_SETTING,
            "Aservice",
            numbers(&[rules::MIX_SERVICE_THREADS]),
        ),
        (
            C4_BLOCKS_SETTING,
            fields::C4,
            numbers(&rules::C4_RULE_BLOCKS),
        ),
        (C45_QUEUES_SETTING, fields::C4, names(&[CHASE_LEV])),
        (C45_QUEUES_SETTING, fields::C5, names(&[CHASE_LEV])),
        (
            D2ND_CANDIDATES_SETTING,
            "D2nd",
            names(&rules::SECOND_PASS_BAR_CANDIDATES),
        ),
        (
            D2ND_THREADS_SETTING,
            "D2nd",
            names(&[rules::SECOND_PASS_EFFICIENCY_THREADS]),
        ),
        (D_LOADS_SETTING, "D2nd", names(&LOADS)),
    ]
}

/// A measure refuses settings that leave out a series a rule of its parts reads.
fn holds_what_the_rules_read(p: &Params) -> Result<(), Stop> {
    for (setting, part, items) in read_by_the_rules() {
        if !p.has_part(part) {
            continue;
        }
        let given = p.names(setting);
        let missing: Vec<&str> = items
            .iter()
            .map(String::as_str)
            .filter(|item| !given.contains(item))
            .collect();
        if !missing.is_empty() {
            return Err(Stop::Usage(format!(
                "{PREFIX}{setting}: the rules of part {part} read {}; a measure needs them (a trial does not)",
                missing.join(", ")
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list of numbers that leaves out a value of its default is kept from the whole name.
    #[test]
    fn a_shorter_list_is_kept_from_the_whole_name() {
        let variable = format!("{PREFIX}{C_PRODUCERS_SETTING}");
        let given = |name: &str| Ok((name == variable).then(|| "1,4".to_owned()));
        let read = read_in(true, &given);
        assert!(read.is_ok(), "{:?}", read.err());
        assert!(bench_runner::short_lists().contains(&variable));
    }

    #[test]
    fn the_defaults_made_from_their_lists_are_the_texts_written_before() {
        assert_eq!(
            D_CANDIDATES_DEFAULT,
            "sequential,rayon-core,rayon-core-scope,chili"
        );
        assert_eq!(
            D2ND_CANDIDATES_DEFAULT,
            "sequential,rayon-core,rayon-core-scope,chili,forte,forte-scope,bevy-tasks"
        );
        assert_eq!(
            A_MODES_DEFAULT,
            "none,interactive,interactive-4,user-initiated,default,utility,background,round-robin-47"
        );
        assert_eq!(A_SERVICE_SERIES_DEFAULT, "economy,idle,idle-while-imaging");
        assert_eq!(B_PAIRS_DEFAULT, "frame-frame,frame-service,service-frame");
        assert_eq!(parts_of(Run::SecondPass), "C4,C5,D2nd");
        assert_eq!(joined_text!(&[] as &[&str]), "");
    }

    fn with(pairs: &[(&str, &str)], trial: bool) -> Result<Params, Stop> {
        let table: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (format!("{PREFIX}{k}"), (*v).to_owned()))
            .collect();
        read_in(trial, &move |name| {
            Ok(table
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone()))
        })
    }

    /// A setting read as another kind than it was checked as is refused, named, never read as
    /// 0 or as nothing: only a fault of the bench does it.
    #[test]
    fn a_setting_read_as_another_kind_is_refused() {
        let read = with(&[], true);
        assert!(read.is_ok());
        let Ok(p) = read else { return };
        let refused = |stop: Stop| stop.message().contains(&format!("{PREFIX}PARTS"));
        assert!(p.whole("PARTS").is_err_and(refused));
        assert!(p.wholes("PARTS").is_err_and(refused));
        assert!(p.real("PARTS").is_err_and(refused));
        assert!(p.whole("ORDER_SEED").is_ok());
    }

    #[test]
    fn defaults_are_valid_for_a_measure_and_a_trial() {
        for trial in [false, true] {
            let read = with(&[], trial);
            assert!(read.is_ok(), "trial {trial}");
        }
        let measure = with(&[], false);
        assert!(measure.is_ok_and(|p| p.wholes("A_THREADS").ok() == Some(vec![1, 4, 8, 12, 16])));
    }

    #[test]
    fn wrong_settings_are_refused() {
        let usage = |r: Result<Params, Stop>| matches!(r, Err(Stop::Usage(_)));
        assert!(usage(with(&[("A_THREADS", "1,x")], false)));
        assert!(usage(with(&[("A_THREADS", "0")], false)));
        assert!(usage(with(&[("PARTS", "A,Z")], false)));
        assert!(usage(with(&[("PARTS", "A,E2")], false)));
        assert!(usage(with(&[("PARTS", "A5")], false)));
        assert!(usage(with(&[("B_WAKES", "1,2")], false)));
        assert!(usage(with(&[("A_LEAST_SEPARATION", "0.5")], false)));
        assert!(usage(with(&[("D_SHAPE", "1,2")], false)));
        assert!(usage(with(&[("B4_LOAD_THREADS", "0")], false)));
        assert!(usage(with(&[("PARTS", "A5,A")], false)));
        assert!(usage(with(&[("PARTS", "B,B")], false)));
        assert!(usage(with(&[("A_INTERRUPT_FACTOR", "1")], false)));
        // 1 000 items a packet: 32 frames at 32 items, more than 31.
        assert!(usage(with(&[("C_FRAMES", "31")], true)));
        assert!(with(&[("C_FRAMES", "32")], true).is_ok());
        // A packet of pushes longer than a producer's share: 12 000 items at 12 producers make
        // 1 000 each.
        assert!(usage(with(&[("C_PACKET_OPS", "1001")], true)));
        assert!(with(&[("C_PACKET_OPS", "1000")], true).is_ok());
        assert!(usage(with(&[("C_PACKET_OPS", "100001")], false)));
        assert!(with(&[("PARTS", "A,B"), ("C_PACKET_OPS", "1001")], true).is_ok());
        // Longer than a consumer's share: one producer leaves each producer 12 000 items, but 8
        // consumers take 1 500 each.
        let one_producer = |ops: &str| with(&[("C_PRODUCERS", "1"), ("C_PACKET_OPS", ops)], true);
        assert!(usage(one_producer("1501")));
        assert!(one_producer("1500").is_ok());
        assert!(usage(with(
            &[("C_CONSUMERS", "16"), ("C_PACKET_OPS", "751")],
            true
        )));
        // No consumer is refused by its kind before the share is drawn.
        assert!(usage(with(&[("C_CONSUMERS", "0")], true)));
        // Without part C, its frames are not checked.
        assert!(with(&[("PARTS", "A,B"), ("C_FRAMES", "31")], true).is_ok());
        assert!(usage(with(
            &[("B4_LOAD_LIMIT_S", "1"), ("B4_LOAD_SETTLE_MS", "1000")],
            false
        )));
        assert!(with(&[("A_SATURATION_THREADS", "0")], false).is_ok());
        // The room of an outcome without bound: at least 16 means, at most 2^20.
        assert!(usage(with(&[("C_PACKET_ROOM", "2")], false)));
        assert!(usage(with(&[("C_PACKET_ROOM", "15")], true)));
        assert!(with(&[("C_PACKET_ROOM", "16")], true).is_ok());
        // Even: the room the probe uses is the one the result writes.
        assert!(usage(with(&[("C_PACKET_ROOM", "1023")], false)));
        assert!(usage(with(&[("C_PACKET_ROOM", "17")], true)));
        // One message says the rule, whatever breaks it, its bounds drawn from the constants.
        let said =
            format!("an even number from {LEAST_PACKET_ROOM} to {MOST_PACKET_ROOM} is expected");
        for wrong in ["17", "2", "1048578", "x"] {
            let message = match with(&[("C_PACKET_ROOM", wrong)], true) {
                Err(Stop::Usage(m)) => m,
                _ => String::new(),
            };
            assert!(message.contains(&said), "{wrong}: {message}");
        }
        assert!(said.contains("from 16 to 1048576"));
        assert!(usage(with(&[("C_PACKET_ROOM", "1048578")], false)));
        assert!(usage(with(
            &[("C_PACKET_ROOM", "18446744073709551615")],
            false
        )));
        assert!(with(&[("C_PACKET_ROOM", "1048576")], false).is_ok());
        assert!(with(&[("PARTS", "E2")], false).is_ok());
        // The second pass: alone, its three parts together in a measure; fewer in a trial; with
        // the parts of the first pass, in their order.
        assert!(with(&[("PARTS", "C4,C5,D2nd")], false).is_ok());
        assert!(usage(with(&[("PARTS", "C4,C5")], false)));
        assert!(with(&[("PARTS", "C4")], true).is_ok());
        assert!(with(&[("PARTS", "A,A5,B,B4,C,C4,C5,D,D2nd,E,F")], false).is_ok());
        assert!(usage(with(&[("PARTS", "D2nd,C4,C5")], false)));
        assert!(usage(with(&[("PARTS", "C4,E2")], false)));
        // Counts said by the machine: numbers, fast, all.
        assert!(
            with(&[("C45_PARTICIPANTS", "all, 3,fast")], false)
                .is_ok_and(|p| p.text("C45_PARTICIPANTS") == "all,3,fast")
        );
        assert!(usage(with(&[("C45_PARTICIPANTS", "0")], false)));
        assert!(usage(with(&[("D2ND_THREADS", "many")], false)));
        assert!(usage(with(&[("C45_QUEUES", "bwos")], false)));
        assert!(usage(with(&[("C4_FRAMES", "1")], false)));
        // A count of round trips given twice would write the same raw file twice.
        assert!(
            with(&[("B4_ROUND_TRIPS", "200,400,200")], false)
                .is_ok_and(|p| p.text("B4_ROUND_TRIPS") == "200,400")
        );
        // The most entries a queue holds, and no more.
        assert!(with(&[("C4_BLOCKS", "64,1024,2147483648")], false).is_ok());
        assert!(usage(with(&[("C4_BLOCKS", "64,1024,2147483649")], false)));
        assert!(
            with(&[("ORDER_SEED", "42")], false)
                .is_ok_and(|p| p.whole("ORDER_SEED").ok() == Some(42))
        );
        assert!(usage(with(&[("ORDER_SEED", "x")], false)));
        assert!(
            with(&[("B4_LOAD_THREADS", "3")], false)
                .is_ok_and(|p| p.whole("B4_LOAD_THREADS").ok() == Some(3))
        );
    }

    #[test]
    fn a_measure_holds_what_the_rules_read_and_a_trial_need_not() {
        let usage = |r: Result<Params, Stop>| matches!(r, Err(Stop::Usage(_)));
        for (setting, short) in [
            ("A_THREADS", "1,4,12"),
            ("A_MODES", "none,interactive,utility"),
            ("A_MIX_FRAME_THREADS", "4"),
            ("A_MIX_SERVICE_THREADS", "2"),
            ("B_SLEEPS_US", "50,1000,200000"),
            ("B_BURST_SIZES", "1,2,4"),
            ("B4_ROUND_TRIPS", "200"),
            ("C_SIZES", "32,64,200"),
            ("C_PRODUCERS", "1,4,16"),
            ("D_THREADS", "1,2,4"),
        ] {
            let pairs: Vec<(&str, &str)> = match setting {
                // As many wakes as sleeps.
                "B_SLEEPS_US" => vec![
                    (setting, short),
                    ("B_WAKES", "1,1,1"),
                    ("B_WARMUP_WAKES", "1,1,1"),
                ],
                _ => vec![(setting, short)],
            };
            assert!(usage(with(&pairs, false)), "{setting}");
            assert!(with(&pairs, true).is_ok(), "{setting}");
        }
        // A part not run does not need its series.
        assert!(with(&[("PARTS", "C"), ("A_THREADS", "1")], false).is_ok());
        // The second pass: what its rules read.
        let second = |pairs: &[(&str, &str)]| {
            let mut all = vec![("PARTS", "C4,C5,D2nd")];
            all.extend_from_slice(pairs);
            with(&all, false)
        };
        assert!(second(&[]).is_ok());
        assert!(usage(second(&[("C4_BLOCKS", "64")])));
        assert!(usage(second(&[("C45_QUEUES", "st3")])));
        assert!(usage(second(&[("D2ND_THREADS", "1,2,8")])));
        assert!(usage(second(&[(
            "D2ND_CANDIDATES",
            "sequential,rayon-core,chili,forte"
        )])));
        assert!(
            second(&[(
                "D2ND_CANDIDATES",
                "sequential,rayon-core,chili,forte,bevy-tasks"
            )])
            .is_ok()
        );
    }

    #[test]
    fn a_run_takes_its_parts_and_a_measure_runs_them_all() {
        let usage = |r: Result<Params, Stop>| matches!(r, Err(Stop::Usage(_)));
        // Named, a run takes its parts when none are given.
        let calm = with(&[("RUN", "calm")], false);
        assert!(calm.as_ref().is_ok_and(
            |p| p.run() == Run::Calm && p.text("PARTS") == "A,Aservice,Aprobe,A5,B,B4,C,D"
        ));
        assert!(
            with(&[("RUN", "bridled-utility")], false).is_ok_and(|p| p.text("PARTS") == "A5start")
        );
        assert!(
            with(&[("RUN", "low-power-on-mains")], false)
                .is_ok_and(|p| p.run() == Run::LowPowerOnMains && p.text("PARTS") == "E2")
        );
        // A measure runs all of them and no other; a trial may run fewer.
        assert!(usage(with(&[("RUN", "calm"), ("PARTS", "A,B")], false)));
        assert!(with(&[("RUN", "calm"), ("PARTS", "A,Aservice")], true).is_ok());
        // `auto`: the run the parts say.
        assert!(with(&[], false).is_ok_and(|p| p.run() == Run::Main));
        assert!(with(&[("PARTS", "E2")], false).is_ok_and(|p| p.run() == Run::LowPower));
        // A5start only in a bridled run, alone; Aservice needs A; E2 only in a low power run.
        assert!(usage(with(&[("PARTS", "A5start")], true)));
        assert!(usage(with(
            &[("RUN", "bridled-background"), ("PARTS", "A,A5start")],
            true
        )));
        assert!(usage(with(&[("PARTS", "Aservice")], true)));
        assert!(usage(with(&[("RUN", "calm"), ("PARTS", "E2")], true)));
        assert!(usage(with(&[("RUN", "everything")], true)));
        // One run at a time; the main run, named, runs its parts too.
        assert!(usage(with(&[("RUN", "calm,main")], true)));
        assert!(usage(with(&[("RUN", "main"), ("PARTS", "A,B")], false)));
        assert!(with(&[("PARTS", "A,B")], false).is_ok());
        // C5 within what a queue of fixed capacity holds.
        assert!(usage(with(&[("C5_TASKS", "4294967296")], true)));
        assert!(usage(with(
            &[
                ("PROBE_ITERATIONS", "4096"),
                ("PROBE_MOST_ITERATIONS", "1024")
            ],
            true
        )));
        // The bounds of the design: from 256 to 1 048 576.
        assert!(usage(with(&[("PROBE_ITERATIONS", "128")], true)));
        assert!(usage(with(&[("PROBE_MOST_ITERATIONS", "2097152")], true)));
        // The rooms bounded at 1 TiB: the bound taken, one byte more refused.
        let most = MOST_LEVEL_ROOM_BYTES.to_string();
        let past = (MOST_LEVEL_ROOM_BYTES + 1).to_string();
        assert!(with(&[("PROBE_LEVEL_MOST_ROOM_BYTES", most.as_str())], true).is_ok());
        assert!(usage(with(
            &[("PROBE_LEVEL_MOST_ROOM_BYTES", past.as_str())],
            true
        )));
        // A long measure not longer than the short one: refused only where the comparison is
        // played, Aprobe of the calm run.
        let short_long = [
            ("PROBE_LEVEL_CALIBRATION_MS", "100"),
            ("PROBE_LEVEL_LONG_CALIBRATION_MS", "100"),
        ];
        assert!(usage(with(
            &[short_long[0], short_long[1], ("RUN", "calm")],
            true
        )));
        assert!(with(&[short_long[0], short_long[1], ("RUN", "main")], true).is_ok());
        assert!(
            with(
                &[
                    short_long[0],
                    short_long[1],
                    ("RUN", "calm"),
                    ("PARTS", "A")
                ],
                true
            )
            .is_ok()
        );
        // One setting read from the settings given, none when they are refused.
        let whole = |name: &str, pairs: &[(&str, &str)]| {
            with(pairs, true).ok().and_then(|p| p.whole(name).ok())
        };
        // The calm remeasure's slice of A, ten times longer, unless given; no longer bound by an
        // image, part A having none.
        let slice = |pairs: &[(&str, &str)]| whole("A_SLICE_US", pairs);
        assert_eq!(slice(&[("RUN", "calm")]), Some(2_000));
        assert_eq!(slice(&[("RUN", "calm"), ("A_SLICE_US", "500")]), Some(500));
        assert_eq!(slice(&[]), Some(200));
        assert_eq!(
            slice(&[("RUN", "calm"), ("A_SLICE_US", "5000")]),
            Some(5_000)
        );
        // Aservice's own slice: 200 µs, 1 000 µs for the calm remeasure, unless given.
        let service = |pairs: &[(&str, &str)]| whole("A_SERVICE_SLICE_US", pairs);
        assert_eq!(service(&[]), Some(200));
        assert_eq!(service(&[("RUN", "calm")]), Some(1_000));
        assert_eq!(
            service(&[("RUN", "calm"), ("A_SERVICE_SLICE_US", "300")]),
            Some(300)
        );
        // At most half an image's computing part (8 333 µs × 0.5 ÷ 2 = 2 083 µs at 120 images a
        // second): 2 083 taken, 2 084 refused; at 240 images a second, 1 000 taken, 2 000 refused.
        assert!(service(&[("RUN", "calm"), ("A_SERVICE_SLICE_US", "2083")]).is_some());
        assert!(usage(with(
            &[("RUN", "calm"), ("A_SERVICE_SLICE_US", "2084")],
            true
        )));
        assert!(service(&[("RUN", "calm"), ("FRAME_RATE", "240")]).is_some());
        assert!(usage(with(
            &[
                ("RUN", "calm"),
                ("FRAME_RATE", "240"),
                ("A_SERVICE_SLICE_US", "2000")
            ],
            true
        )));
        // Without Aservice, the bound does not apply.
        assert!(service(&[("A_SERVICE_SLICE_US", "4100")]).is_some());
    }

    #[test]
    fn the_names_of_the_settings_are_unique() {
        let mut names: Vec<&str> = all().map(|s| s.name).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }
}
