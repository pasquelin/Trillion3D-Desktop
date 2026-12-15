//! The names of the runs of part A, which the probe plays and the command reads (`#[path]`):
//! written once.

/// The mix of frame threads with service threads in the utility class.
pub const MIX_UTILITY: &str = "mix-utility";
/// The mix of frame threads with service threads in the background class.
pub const MIX_BACKGROUND: &str = "mix-background";
/// The run of the frame threads alone next to a mix, against which the mix is read.
pub const FRAME_ALONE: &str = "frame-alone";
