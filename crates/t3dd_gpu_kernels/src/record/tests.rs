//! The blocks the recording pushes, without a card; the recording on the card is proved by the
//! sealed tests (`sealed_tests`).

use super::*;

/// Counts what `act` allocates on this thread, and gives what `act` gave.
fn allocations<R>(act: impl FnOnce() -> R) -> (u64, R) {
    let mut result = None;
    let counted = allocation_counter::measure(|| result = Some(act()));
    match result {
        Some(result) => (counted.count_total, result),
        None => panic!("the measure runs what it measures"),
    }
}

/// A count the GPU writes names its buffer and its word; the capacity names none.
#[test]
fn a_written_count_names_its_buffer() {
    let plan = ScanPlan::new(5000).unwrap_or_else(|error| panic!("{error}"));
    let written = ItemCount::Written {
        buffer: BindIndex(9),
        word: 3,
    };
    let push = tiled_push(plan.grid(), plan.tiles(), plan.capacity(), written);
    assert_eq!((push.count, push.count_word), (9, 3));
    assert_eq!((push.capacity, push.tiles, push.grid_x), (5000, 5, 5));
    let push = tiled_push(
        plan.grid(),
        plan.tiles(),
        plan.capacity(),
        ItemCount::Capacity,
    );
    assert_eq!(push.count, NO_CASE);
    assert_eq!(case_or_none(None), NO_CASE);
}

/// The planning and the blocks of every kernel allocate nothing: the part of the recording this
/// crate adds to the pass, on the path of an image. Fault seen failing: a block built in a `Vec`.
#[test]
fn planning_and_blocks_allocate_nothing() {
    let (allocated, words) = allocations(|| {
        let mut words = 0_u64;
        for capacity in [1, 1000, 1 << 20] {
            let scan = ScanPlan::new(capacity).unwrap_or_else(|error| panic!("{error}"));
            let sort = SortPlan::new(capacity, 32).unwrap_or_else(|error| panic!("{error}"));
            let compact = CompactPlan::new(capacity).unwrap_or_else(|error| panic!("{error}"));
            let push = tiled_push(scan.grid(), scan.tiles(), capacity, ItemCount::Capacity);
            words += u64::from(push.tiles);
            words += u64::from(sort.spine_words()) + u64::from(compact.spine_words());
        }
        words
    });
    assert_eq!(allocated, 0);
    assert!(words > 0);
}
