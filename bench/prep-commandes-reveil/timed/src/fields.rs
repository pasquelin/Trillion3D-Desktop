//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const BLOCK_NS: &str = "block_ns";
pub const CALL_NS: &str = "call_ns";
pub const CALLS_PER_BLOCK: &str = "calls_per_block";
pub const CANDIDATE: &str = "candidate";
pub const CANDIDATES: &str = "candidates";
pub const CONNECTIONS: &str = "connections";
pub const CPU_NS: &str = "cpu_ns";
pub const DESCRIBE: &str = "describe";
pub const ENDPOINT_CLASS: &str = "endpoint_class";
pub const FORM: &str = "form";
/// The load of a paced series on idle cores, and the mode of the measured program that holds a
/// form at rest.
pub const IDLE: &str = "idle";
pub const INVOLUNTARY_SWITCHES: &str = "involuntary_switches";
pub const LATE_WAKES: &str = "late_wakes";
pub const LATENCY_NS: &str = "latency_ns";
pub const LOAD: &str = "load";
pub const LOAD_THREADS: &str = "load_threads";
pub const LOADS: &str = "loads";
pub const OUTPUT: &str = "output";
pub const RATE_HZ: &str = "rate_hz";
pub const RATES: &str = "rates";
pub const RECEIVER_CLASS: &str = "receiver_class";
pub const REFUSED_BLOCK_NS: &str = "refused_block_ns";
pub const REFUSED_WAKES: &str = "refused_wakes";
pub const RUN: &str = "run";
/// The load of a paced series on saturated cores.
pub const SATURATED: &str = "saturated";
pub const SCRATCH: &str = "scratch";
pub const SECONDS: &str = "seconds";
pub const SERIES: &str = "series";
pub const SYSTEM_NS: &str = "system_ns";
pub const T: &str = "t";
pub const THREADS_OF_PROCESS: &str = "threads_of_process";
pub const UNSEEN_WAKES: &str = "unseen_wakes";
pub const USER_NS: &str = "user_ns";
pub const VOLUNTARY_SWITCHES: &str = "voluntary_switches";
pub const WAKER_CLASS: &str = "waker_class";
pub const WAKES: &str = "wakes";
pub const WALL_NS: &str = "wall_ns";
pub const WARMUP: &str = "warmup";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const ACK_TIMEOUT_MS: &str = "ack-timeout-ms";
pub const CHANNEL_CAPACITY: &str = "channel-capacity";
pub const CONTENTION_BLOCK: &str = "contention-block";
pub const CONTENTION_CALLS: &str = "contention-calls";
pub const CONTENTION_THREADS: &str = "contention-threads";
pub const ENDPOINT_CLASS_OPTION: &str = "endpoint-class";
pub const LOAD_THREADS_OPTION: &str = "load-threads";
pub const MAX_CONNECTIONS: &str = "max-connections";
pub const POLL_INTERVAL_US: &str = "poll-interval-us";
pub const SETTLE_SECONDS: &str = "settle-seconds";
pub const WAKER_CLASS_OPTION: &str = "waker-class";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const A1: &str = "A1";
pub const B1: &str = "B1";
pub const C1: &str = "C1";
pub const C2: &str = "C2";
pub const C3: &str = "C3";
pub const T_WORD: &str = "T";
