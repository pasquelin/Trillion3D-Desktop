//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const COUNTERS: &str = "counters";
pub const COUNTS_ALLOCATIONS: &str = "counts_allocations";
pub const ID: &str = "id";
pub const INFO: &str = "info";
pub const SAMPLES: &str = "samples";
