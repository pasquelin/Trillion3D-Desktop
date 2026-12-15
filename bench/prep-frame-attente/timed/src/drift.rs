//! The verdicts of the drift of the delays of a grid, which the measured program writes and the
//! rules of the command read (`#[path]`): written once.

/// The delays of the last tenth of a grid exceed those of the first beyond the noise.
pub const DELAYS_GROW: &str = "delays grow";
/// The delays of the last tenth of a grid are under those of the first beyond the noise.
pub const DELAYS_SHRINK: &str = "delays shrink";
