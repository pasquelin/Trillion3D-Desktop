//! The bytes a list holds, counted one way for every count of memory of the crate.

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
