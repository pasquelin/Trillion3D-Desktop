//! The fields of a series that the measured program writes and the rules of the command read
//! (`#[path]`): written once.

/// The mean cost of a call of the waker, less the same mean of the empty clock pairs, in ns.
pub const WAKER_COST_MEAN: &str = "waker_cost_mean_less_clock_ns";
/// The mean of the lowest share of those calls, less the clock, in ns.
pub const WAKER_COST_LOWEST_MEAN: &str = "waker_cost_lowest_mean_less_clock_ns";
/// The CPU time of the process per second of the sleeper, in ns.
pub const PROCESS_CPU_PER_SECOND: &str = "process_cpu_ns_per_second";
/// The thermal pressure before a series.
pub const THERMAL_BEFORE: &str = "thermal_pressure_level_before";
/// The thermal pressure after it.
pub const THERMAL_AFTER: &str = "thermal_pressure_level_after";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const ASKED: &str = "asked";
pub const ASLEEP: &str = "asleep";
pub const AVAILABLE_PARALLELISM: &str = "available_parallelism";
pub const AWAKE: &str = "awake";
pub const BORN: &str = "born";
pub const CHANNEL_CAPACITY: &str = "channel_capacity";
pub const CLASS: &str = "class";
pub const CLOCK_PAIRS: &str = "clock_pairs";
pub const CLOCK_TICK_NS: &str = "clock_tick_ns";
pub const COMPUTING: &str = "computing";
pub const CONDUCTOR: &str = "conductor";
pub const CONDUCTOR_CLASSES: &str = "conductor_classes";
pub const CONDUCTOR_STATES: &str = "conductor_states";
pub const CPU_SHARE_OF_A_CORE: &str = "cpu_share_of_a_core";
pub const DEADLINE_NS: &str = "deadline_ns";
pub const DEADLINES_NS: &str = "deadlines_ns";
pub const DEGRADED: &str = "degraded";
pub const DRIFT: &str = "drift";
pub const FASTEST_THREADS: &str = "fastest_threads";
pub const FIRST_CLASS: &str = "first_class";
pub const FORM: &str = "form";
pub const FORMS: &str = "forms";
pub const GRID: &str = "grid";
pub const GRID_HZ: &str = "grid_hz";
/// How many rates of the measure ran in launches before this one (a measure in pieces).
pub const GRID_RATES_BEFORE: &str = "grid_rates_before";
pub const GRID_SECONDS: &str = "grid_seconds";
pub const IDLE: &str = "idle";
pub const IQR: &str = "iqr";
pub const KEPT_PERCENT: &str = "kept_percent";
pub const KIND: &str = "kind";
pub const LATENCY_NS: &str = "latency_ns";
pub const LATENCY_P99_PER_ROUND: &str = "latency_p99_per_round";
pub const LATENESS_NS: &str = "lateness_ns";
pub const LEAST_BATCH_US: &str = "least_batch_us";
pub const LOAD: &str = "load";
pub const LOAD_CLASSES: &str = "load_classes";
pub const LOAD_THREADS: &str = "load_threads";
pub const MECHANISMS: &str = "mechanisms";
pub const MEMORY: &str = "memory";
pub const N: &str = "n";
pub const NS_PER_PASS: &str = "ns_per_pass";
pub const P50: &str = "p50";
pub const P95: &str = "p95";
pub const P99: &str = "p99";
pub const P99_9: &str = "p99_9";
pub const P99_9_LEAST_WAITS: &str = "p99_9_least_waits";
pub const PASS: &str = "pass";
pub const PASSES: &str = "passes";
pub const PERIOD_NS: &str = "period_ns";
pub const READY: &str = "ready";
pub const RELATIVE: &str = "relative";
pub const ROUND_WAITS: &str = "round_waits";
pub const ROUND_WAKES: &str = "round_wakes";
pub const RUNS: &str = "runs";
pub const SAMPLE_MS: &str = "sample_ms";
pub const SAMPLES: &str = "samples";
pub const SEED: &str = "seed";
pub const SERIES: &str = "series";
pub const SERIES_LIMIT_NS: &str = "series_limit_ns";
pub const SETTLE_MS: &str = "settle_ms";
pub const SETTLE_US: &str = "settle_us";
pub const SIZES: &str = "sizes";
pub const SLEEPER: &str = "sleeper";
pub const START: &str = "start";
pub const STARTED: &str = "started";
pub const STEP_NS: &str = "step_ns";
pub const STOP: &str = "stop";
pub const THREADS: &str = "threads";
pub const TICK_CHANGES: &str = "tick_changes";
pub const TIMEOUT_MS: &str = "timeout_ms";
pub const VERDICT: &str = "verdict";
pub const WAITS: &str = "waits";
pub const WAKE: &str = "wake";
pub const WAKER: &str = "waker";
pub const WAKER_COST_NS: &str = "waker_cost_ns";
pub const WAKER_STATES: &str = "waker_states";
pub const WAKES: &str = "wakes";
pub const WARMUP_BATCHES_COMPARED: &str = "warmup_batches_compared";
pub const WARMUP_MS: &str = "warmup_ms";
pub const WARMUP_WAITS: &str = "warmup_waits";
pub const WARMUP_WAKES: &str = "warmup_wakes";

// The classes a waiting thread, or a load thread, may take: none posed, the class of a new
// thread; the highest class of the platform; or a POSIX policy of fixed priority, at the highest
// priority of that policy (`002-boucle-d-image` A22.7, way A4').
/// No class posed.
pub const UNSET: &str = "unset";
/// The highest class of the platform.
pub const CRITICAL: &str = "critical";
/// The POSIX policy `SCHED_FIFO`, at its highest priority.
pub const FIFO: &str = "fifo";
/// The POSIX policy `SCHED_RR`, at its highest priority.
pub const ROUND_ROBIN: &str = "round-robin";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const RAW_OPTION: &str = "--raw";
pub const B1: &str = "B1";
pub const B1F: &str = "B1F";
pub const B1F_STORE: &str = "B1F-store";
pub const B2: &str = "B2";
pub const B3: &str = "B3";
pub const D1: &str = "D1";
pub const D2: &str = "D2";
pub const W1: &str = "W1";
pub const W2: &str = "W2";
pub const W3: &str = "W3-";
pub const W4_DEFAULT: &str = "W4-default";
pub const W4_SPIN_HINT: &str = "W4-spin-hint";
/// The wait on a semaphore of the dispatch library of Apple, with a deadline (`002-boucle-d-image`
/// A22.7, way A2').
pub const W5: &str = "W5";
/// The wait on a strict timer of Apple's kernel (`kqueue`, `NOTE_CRITICAL`; `002-boucle-d-image`
/// A22.7, way A3 without `unsafe`).
pub const W6: &str = "W6";
