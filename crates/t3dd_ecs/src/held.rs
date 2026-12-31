//! The bytes a list or a hash table holds, counted one way for every count of memory of the
//! crate, and the block of a table counted again in its account when its room changed.

/// Fixed (math): the bits of a byte, by which the room of a set of bits is counted in bytes:
/// the one constant of the crate for it.
pub(crate) const BYTE_BITS: usize = u8::BITS as usize;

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

/// The bytes the block of `table` holds, as its hash table allocated it: every case, full or
/// empty, with its byte of control, and the control bytes past the last case; 0 for a table
/// that never took a block. Read from the layout of the block, in constant time, saturated in
/// the width of the reports.
pub(crate) fn held_by_table<K: Eq + core::hash::Hash, V>(
    table: &t3dd_collections::FastMap<K, V>,
) -> u64 {
    u64::try_from(table.allocation_size()).unwrap_or(u64::MAX)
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

#[cfg(test)]
mod tests {
    use t3dd_collections::{FastHash, FastMap};

    use super::{bytes_of, held_by_table};

    #[test]
    fn a_table_is_counted_as_the_heap_gave_it() {
        // Never allocated: nothing held.
        assert_eq!(held_by_table(&FastMap::<u64, u64>::default()), 0);
        let mut table = None;
        let asked = allocation_counter::measure(|| {
            table = Some(FastMap::<u64, u64>::with_capacity_and_hasher(
                100,
                FastHash::default(),
            ));
        })
        .bytes_total;
        let table = table.unwrap_or_default();
        assert_eq!(held_by_table(&table), asked);
        // More than its entries alone: the empty cases and the bytes of control.
        assert!(held_by_table(&table) > bytes_of(table.capacity(), size_of::<(u64, u64)>()));
    }
}
