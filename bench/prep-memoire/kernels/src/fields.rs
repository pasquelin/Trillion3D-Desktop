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
