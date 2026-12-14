//! The widest group of elements a structure-of-arrays loop takes at once, which the loops check
//! their sizes with and the command its setting (`#[path]`): written once.

/// Fixed (structure): the widest group of elements a structure-of-arrays loop takes at once:
/// every size is a multiple of it, and holds at least two groups.
pub const WIDEST_GROUP: u64 = 8;

/// The rule every size follows, as a refusal says it.
pub fn sizes_rule() -> String {
    format!(
        "every size must be a multiple of {WIDEST_GROUP}, at least {}",
        2 * WIDEST_GROUP
    )
}
