//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const ANSWERS_COMPARED: &str = "answers_compared";
pub const ANSWERS_DIFFERING: &str = "answers_differing";
pub const BYTES: &str = "bytes";
pub const CLIENTS: &str = "clients";
pub const DESCRIBE: &str = "describe";
pub const FORM: &str = "form";
pub const FORMS: &str = "forms";
pub const HOPS: &str = "hops";
pub const IDLE: &str = "idle";
pub const LOAD_THREADS: &str = "load_threads";
pub const OUTPUT: &str = "output";
pub const ROUND_TRIP_NS: &str = "round_trip_ns";
pub const ROUND_TRIPS: &str = "round_trips";
pub const RUN: &str = "run";
pub const RUNS: &str = "runs";
pub const SATURATED: &str = "saturated";
pub const SCRATCH: &str = "scratch";
pub const SEED: &str = "seed";
pub const SERIES: &str = "series";
pub const SIZES: &str = "sizes";
pub const TCP: &str = "tcp";
pub const TRANSPORT: &str = "transport";
pub const TRANSPORTS: &str = "transports";
pub const WARMUP: &str = "warmup";
pub const UNIX: &str = "unix";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const CHECKED_ROUND_TRIPS: &str = "checked-round-trips";
pub const CONNECT_PAUSE_MS: &str = "connect-pause-ms";
pub const CONNECT_TRIES: &str = "connect-tries";
pub const LOAD_THREADS_OPTION: &str = "load-threads";
pub const MAX_CONNECTIONS: &str = "max-connections";
pub const MAX_FRAME_BYTES: &str = "max-frame-bytes";
pub const READ_BUFFER_BYTES: &str = "read-buffer-bytes";
pub const RELAY_CLASS: &str = "relay-class";
pub const ROUND_TRIPS_OPTION: &str = "round-trips";
pub const SATURATED_ROUND_TRIPS: &str = "saturated-round-trips";
pub const SATURATED_SIZES: &str = "saturated-sizes";
pub const SERVER_CLASS: &str = "server-class";
