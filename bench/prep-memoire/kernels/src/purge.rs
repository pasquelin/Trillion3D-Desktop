//! The options of mimalloc the bench reads or gives: written once, read by the loads and by the
//! command (`#[path]`).

/// The variable of mimalloc that sets its purge delay, in ms; the bench's command gives it, at
/// 0, to the launches of the mode `purge-zero` only (README.md, « Complément 2 »), and refuses
/// any variable of mimalloc from its own caller.
pub const PURGE_DELAY_VARIABLE: &str = "MIMALLOC_PURGE_DELAY";
/// Its value in those launches: purge at once, at each page freed.
pub const PURGE_DELAY_ZERO: &str = "0";
/// The prefix of the options mimalloc reads from the environment as it starts. mimalloc reads
/// their names whatever their case (`_mi_strnicmp` in `prim.c`): `mimalloc_purge_delay` is its
/// purge delay too.
pub const MIMALLOC_PREFIX: &str = "MIMALLOC_";
