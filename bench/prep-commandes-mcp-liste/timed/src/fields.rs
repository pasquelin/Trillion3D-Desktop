//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const BYTES: &str = "bytes";
pub const CALL: &str = "call";
pub const CURSOR: &str = "cursor";
pub const DESCRIBE: &str = "describe";
pub const FULL: &str = "full";
pub const HTTP: &str = "http";
pub const KIND: &str = "kind";
pub const KINDS: &str = "kinds";
pub const OUTPUT: &str = "output";
pub const PAGE: &str = "page";
pub const PAGE_SIZE: &str = "page_size";
pub const REQUESTS: &str = "requests";
pub const REQUESTS_PER_SAMPLE: &str = "requests_per_sample";
pub const RESULT: &str = "result";
pub const RMCP: &str = "rmcp";
pub const ROUND_TRIP_NS: &str = "round_trip_ns";
pub const RUN: &str = "run";
pub const SCRATCH: &str = "scratch";
pub const SEED: &str = "seed";
pub const SERIALIZE: &str = "serialize";
pub const SERIES: &str = "series";
pub const SERVER_ALLOCATIONS: &str = "server_allocations";
pub const SERVER_BYTES_ALLOCATED: &str = "server_bytes_allocated";
pub const SERVER_NS: &str = "server_ns";
pub const SERVER_REALLOCATIONS: &str = "server_reallocations";
pub const SERVERS: &str = "servers";
pub const STDIO: &str = "stdio";
pub const TOOLS: &str = "tools";
pub const TRANSPORT: &str = "transport";
pub const TRANSPORTS: &str = "transports";
pub const WARMUP: &str = "warmup";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const ARGUMENTS_BYTES: &str = "arguments-bytes";
pub const PAGE_SIZE_OPTION: &str = "page-size";
pub const TTL_MS: &str = "ttl-ms";
