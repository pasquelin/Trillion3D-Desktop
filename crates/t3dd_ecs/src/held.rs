//! The bytes a list holds, counted one way for every count of memory of the crate, and the
//! block of a table counted again in its account when its room changed.

/// The bytes of `count` values of `size` bytes, saturated, in the width of the reports.
pub(crate) fn bytes_of(count: usize, size: usize) -> u64 {
    u64::try_from(count.saturating_mul(size)).unwrap_or(u64::MAX)
}

/// The bytes the room of `list` holds (its capacity, not its length), saturated.
pub(crate) fn room_of<T>(list: &Vec<T>) -> usize {
    list.capacity().saturating_mul(size_of::<T>())
}

/// [`room_of`], in the width of the reports.
pub(crate) fn held_by<T>(list: &Vec<T>) -> u64 {
    bytes_of(list.capacity(), size_of::<T>())
}

/// Counts again in `account` the block of a table whose room went from `before` to `after`
/// bytes, a table that is a block only while it holds room: given back at its old size when it
/// held any, taken at its new one when it holds any; nothing when the room is the same.
pub(crate) fn recount_block(account: t3dd_alloc::MemoryAccount, before: usize, after: usize) {
    if before == after {
        return;
    }
    if before > 0 {
        account.block_given_back(before);
    }
    if after > 0 {
        account.block_taken(after);
    }
}
