//! The names the loads and the command both write: a key of the parameters the command gives,
//! and the measures of the loads its rules read (`#[path]`): written once.

/// The parameter of the frames of B between two readings after a reset.
pub const B_FRAMES_PER_RESET_SAMPLE: &str = "b_frames_per_reset_sample";
/// A1: the growth of the footprint when every object is live, in MiB.
pub const FOOTPRINT_GROWTH_AT_FULL: &str = "footprint_growth_at_full_mib";
/// B: the time a member takes and gives back its slices, per frame, in µs.
pub const MEMBER_TAKE_AND_GIVE_BACK: &str = "member_take_and_give_back_us_per_frame";
/// B: the calls to the global allocator per frame.
pub const GLOBAL_ALLOCATIONS_PER_FRAME: &str = "global_allocations_per_frame";
/// B: the footprint kept after a reset, in MiB.
pub const FOOTPRINT_KEPT_AFTER_RESET: &str = "footprint_kept_after_reset_mib";
/// B: the resident memory kept after a reset, in MiB.
pub const RESIDENT_KEPT_AFTER_RESET: &str = "resident_kept_after_reset_mib";
/// B: the live bytes kept after a reset.
pub const LIVE_BYTES_KEPT_AFTER_RESET: &str = "live_bytes_kept_after_reset";
/// C: the stale handles answered after their slot was reused.
pub const STALE_HANDLES_ANSWERED: &str = "stale_handles_answered_after_reuse";

/// A5: the share of the resident memory kept that the gain could reclaim, read `last` ms after
/// the release.
pub fn reclaimable_gain_share(last: impl std::fmt::Display) -> String {
    format!("reclaimable_gain_share_of_kept_resident_at_{last}ms")
}

// The other names both sides write, each held by a constant of its own name in capitals.
pub const A1_BATCHES: &str = "a1_batches";
pub const A1_SIZES: &str = "a1_sizes";
pub const A2_OBJECTS_PER_SAMPLE: &str = "a2_objects_per_sample";
pub const A2_PAIRS: &str = "a2_pairs";
pub const A2_QUEUE_CAPACITY: &str = "a2_queue_capacity";
pub const A2_WARMUP_SAMPLES: &str = "a2_warmup_samples";
pub const A3_ALTERNATE: &str = "a3_alternate";
pub const A3_CYCLES: &str = "a3_cycles";
pub const A3_PUSH_BYTES: &str = "a3_push_bytes";
pub const A3_TARGETS: &str = "a3_targets";
pub const A3_WARMUP_CYCLES: &str = "a3_warmup_cycles";
pub const A5_ACTIVITY_BYTES: &str = "a5_activity_bytes";
pub const A5_ACTIVITY_MS: &str = "a5_activity_ms";
pub const A5_BLOCK_BYTES: &str = "a5_block_bytes";
pub const A5_BYTES: &str = "a5_bytes";
pub const A5_MODE: &str = "a5_mode";
pub const A5_NUDGE_BYTES: &str = "a5_nudge_bytes";
pub const A5_NUDGE_DELAY_MS: &str = "a5_nudge_delay_ms";
pub const A5_TIMES_MS: &str = "a5_times_ms";
pub const A_SET: &str = "a_set";
pub const A_THREADS: &str = "a_threads";
pub const ALLOCATED_BYTES: &str = "allocated_bytes";
pub const ALLOCATOR: &str = "allocator";
pub const ALLOCATOR_ENVIRONMENT: &str = "allocator_environment";
pub const B_COUNT_FRAMES: &str = "b_count_frames";
pub const B_COUNTS: &str = "b_counts";
pub const B_FRAMES: &str = "b_frames";
pub const B_LARGE_SLICE: &str = "b_large_slice";
pub const B_SIZES: &str = "b_sizes";
pub const B_SMALL_SLICE_MAX: &str = "b_small_slice_max";
pub const B_SMALL_SLICE_MIN: &str = "b_small_slice_min";
pub const B_SMALL_SLICES: &str = "b_small_slices";
pub const B_THREADS: &str = "b_threads";
pub const B_WARMUP_FRAMES: &str = "b_warmup_frames";
pub const BATCH: &str = "batch";
pub const BUMPALO: &str = "bumpalo";
pub const BYTES: &str = "bytes";
pub const C_BLOCK_BYTES: &str = "c_block_bytes";
pub const C_COUNTS: &str = "c_counts";
pub const C_SIZES: &str = "c_sizes";
pub const CANDIDATE: &str = "candidate";
pub const CAP: &str = "cap";
pub const CASES: &str = "cases";
pub const COUNT: &str = "count";
pub const D1_MONOTONY_CALLS: &str = "d1_monotony_calls";
pub const D1_MONOTONY_THREADS: &str = "d1_monotony_threads";
pub const D2_COUNT_READS: &str = "d2_count_reads";
pub const D2_SYSCTL_NAME: &str = "d2_sysctl_name";
pub const E_BUSY_BYTES: &str = "e_busy_bytes";
pub const E_EXACT_BLOCKS: &str = "e_exact_blocks";
pub const E_EXACT_GROW_BYTES: &str = "e_exact_grow_bytes";
pub const E_OTHER_THREADS: &str = "e_other_threads";
pub const F_COUNTS: &str = "f_counts";
pub const FOOTPRINT_KEPT_AFTER_MIB: &str = "footprint_kept_after_mib";
pub const G_PACKET_WRITES: &str = "g_packet_writes";
pub const G_RECORDS_PER_WRITER: &str = "g_records_per_writer";
pub const G_SINGLE_EVERY: &str = "g_single_every";
pub const G_WINDOW_MS: &str = "g_window_ms";
pub const G_WRITERS: &str = "g_writers";
pub const GLOBAL_BYTES_PER_FRAME: &str = "global_bytes_per_frame";
pub const GROWING_INSERT_NS: &str = "growing_insert_ns";
pub const GROWTHS_PER_FILL: &str = "growths_per_fill";
pub const JEMALLOC: &str = "jemalloc";
pub const LOST_SHARE: &str = "lost_share";
pub const MACHINE_CACHE_LINE_BYTES: &str = "machine_cache_line_bytes";
pub const MACHINE_CACHE_LINE_ERROR: &str = "machine_cache_line_error";
pub const MADE_PACKET_SHARE: &str = "made_packet_share";
pub const MADE_SINGLE_WRITE_NS: &str = "made_single_write_ns";
pub const MIMALLOC2: &str = "mimalloc2";
pub const MIMALLOC_VERSION: &str = "mimalloc_version";
pub const MODE: &str = "mode";
pub const NS_PER_CALL: &str = "ns_per_call";
pub const NS_PER_OBJECT: &str = "ns_per_object";
pub const NUDGE_AT_MS: &str = "nudge_at_ms";
pub const ORDER_SEED: &str = "order_seed";
pub const OWN_LINE_BYTES: &str = "own_line_bytes";
pub const PAIRS: &str = "pairs";
pub const PARAMS: &str = "params";
pub const PARTS: &str = "parts";
pub const PRESSURE_READING: &str = "pressure_reading";
pub const PROCESSES: &str = "processes";
pub const PURGE_DELAY_ZERO: &str = "purge_delay_zero";
pub const Q_A4_MOOT_SHARE: &str = "q_a4_moot_share";
pub const QUANTA: &str = "quanta";
pub const READER_RECORDS_PER_S: &str = "reader_records_per_s";
pub const REFUSED_SINGLE_WRITE_NS: &str = "refused_single_write_ns";
pub const RESET_US_PER_FRAME: &str = "reset_us_per_frame";
pub const RESIDENT_KEPT_AFTER_MIB: &str = "resident_kept_after_mib";
pub const REVERSE: &str = "reverse";
pub const ROUNDS: &str = "rounds";
pub const SAME: &str = "same";
pub const SAMPLE_MS: &str = "sample_ms";
pub const SAMPLES: &str = "samples";
pub const SEED: &str = "seed";
pub const SET: &str = "set";
pub const SHARE: &str = "share";
pub const SLAB: &str = "slab";
pub const SLICES_US_PER_FRAME: &str = "slices_us_per_frame";
pub const SLOTMAP: &str = "slotmap";
pub const SNMALLOC: &str = "snmalloc";
pub const STATS_ALLOC: &str = "stats_alloc";
pub const STD: &str = "std";
pub const SYSCTL: &str = "sysctl";
pub const SYSTEM: &str = "system";
pub const TARGET: &str = "target";
pub const THREADS: &str = "threads";
pub const THUNDERDOME: &str = "thunderdome";
pub const US_PER_CYCLE: &str = "us_per_cycle";
pub const VALUE: &str = "value";
pub const WARMUP_MS: &str = "warmup_ms";
pub const WORST_GROWING_INSERT_US: &str = "worst_growing_insert_us";
pub const WORST_INSERT_US: &str = "worst_insert_us";
pub const WRITE_NS: &str = "write_ns";
pub const MIMALLOC3: &str = "mimalloc3";
pub const NS_PER_PAIR: &str = "ns_per_pair";

// The names of the modes of A5, as the command gives them and the loads read them.
pub const IDLE: &str = "idle";
pub const ACTIVE: &str = "active";
pub const PURGE_ZERO: &str = "purge-zero";
pub const NUDGE: &str = "nudge";
/// The metric Q-G1 compares: per write, the median of the packets of a window in which every
/// write was made, none refused.
pub const MADE_WRITE_NS: &str = "made_write_ns";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const ALLOCATION_COUNTER: &str = "allocation-counter";
pub const BLINK_ALLOC: &str = "blink-alloc";
pub const BUMP_SCOPE: &str = "bump-scope";
pub const BUMP_SCOPE_POOL: &str = "bump-scope-pool";
pub const BUMPALO_HERD: &str = "bumpalo-herd";
pub const COUNT_ALLOCATION_COUNTER: &str = "count-allocation-counter";
pub const COUNT_CAP: &str = "count-cap";
pub const COUNT_STATS_ALLOC: &str = "count-stats-alloc";
pub const CROSSBEAM_SHARED_QUEUE: &str = "crossbeam-shared-queue";
pub const HASHBROWN_FOLDHASH: &str = "hashbrown-foldhash";
pub const HASHBROWN_RUSTC_HASH: &str = "hashbrown-rustc-hash";
pub const HEAP_BOX: &str = "heap-box";
pub const KEPT_CAPACITY: &str = "kept-capacity";
pub const RTRB_RING_PER_WRITER: &str = "rtrb-ring-per-writer";
pub const SLOTMAP_DENSE: &str = "slotmap-dense";
pub const STD_SIPHASH: &str = "std-siphash";
pub const WITNESS_BLOCKS: &str = "witness-blocks";
pub const WITNESS_FLAT: &str = "witness-flat";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const SIZES_OPTION: &str = "--sizes";
pub const SYSCTL_OPTION: &str = "--sysctl";
pub const A1: &str = "A1";
pub const A2: &str = "A2";
pub const A3: &str = "A3";
pub const A4: &str = "A4";
pub const A5: &str = "A5";
pub const A6: &str = "A6";
pub const B: &str = "B";
pub const C: &str = "C";
pub const D1: &str = "D1";
pub const D1_MONOTONY: &str = "D1-monotony";
pub const D2: &str = "D2";
pub const E: &str = "E";
pub const E_EXACT: &str = "E-exact";
pub const F: &str = "F";
pub const G: &str = "G";
pub const G_CLOCK: &str = "G-clock";
pub const HISTOGRAM: &str = "histogram";
pub const ID: &str = "id";
pub const INFO: &str = "info";
pub const METRICS: &str = "metrics";
pub const PART: &str = "part";
pub const RESOLUTION: &str = "resolution";
pub const UNIT: &str = "unit";
