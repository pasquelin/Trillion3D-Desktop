//! The blocks the recording pushes, without a card; the recording on the card, and that it
//! allocates nothing, are proved by the sealed tests (`sealed_tests`).

use super::*;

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
