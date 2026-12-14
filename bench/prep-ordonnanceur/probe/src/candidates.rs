//! The candidates of part D, which the probe plays and the command chooses among (`#[path]`):
//! written once.

/// The candidates, by name. `rayon-core-scope` and `forte-scope` run D3 only, as chains of
/// `spawn` in a scope (each task spawns the next); `bevy-tasks` runs D3 the same way, its only
/// way; the others run D3 as chains of `join`.
pub const CANDIDATES: [&str; 7] = [
    "sequential",
    "rayon-core",
    "rayon-core-scope",
    "chili",
    "forte",
    "forte-scope",
    "bevy-tasks",
];
