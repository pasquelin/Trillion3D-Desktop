//! The counts of a round trip that the measured program writes and the rules of the command read
//! (`#[path]`): written once.

/// The keys read back differing from those written.
pub const KEYS_DIFFERING: &str = "keys_differing";
/// The curves read back differing from those written.
pub const CURVES_DIFFERING: &str = "curves_differing";
/// The keys read back at another place.
pub const MISPLACED: &str = "misplaced";
/// The keys read back on another image, exactly.
pub const KEYS_ON_ANOTHER_IMAGE_EXACT: &str = "keys_on_another_image_exact";
