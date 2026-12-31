//! The plans of the kernels: their tiles, grids and words.

use super::*;
use crate::format::MOST_GROUPS_PER_AXIS;

/// A capacity of one item is one tile; one more item than a tile is two; the spine holds two
/// words per tile and the total, at the same word whatever the tiles. Fault to see failing: the total
/// after the last tile, read elsewhere by who knows only the largest plan.
#[test]
fn a_scan_has_one_tile_per_tile_of_items() {
    let one = ScanPlan::new(1).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        (one.tiles(), one.spine_words(), one.total_word()),
        (1, 3, 0)
    );
    let two = ScanPlan::new(TILE_ITEMS + 1).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((two.tiles(), two.spine_words()), (2, 5));
    assert_eq!(two.total_word(), one.total_word());
    assert_eq!(two.grid().groups(), [2, 1, 1]);
    assert_eq!(ScanPlan::new(0), Err(KernelError::Empty));
}

/// Past the groups of one axis, the tiles lie in rows: every tile has its group.
#[test]
fn many_tiles_lie_in_rows() {
    let plan = ScanPlan::new(u32::MAX).unwrap_or_else(|error| panic!("{error}"));
    let [width, rows, depth] = plan.grid().groups();
    assert_eq!(width, MOST_GROUPS_PER_AXIS);
    assert_eq!(depth, 1);
    assert!(u64::from(width) * u64::from(rows) >= u64::from(plan.tiles()));
    assert!(u64::from(width) * u64::from(rows - 1) < u64::from(plan.tiles()));
}

/// One pass per digit; the table holds one count per digit and per tile.
#[test]
fn a_sort_has_one_pass_per_digit() {
    let plan = SortPlan::new(3 * TILE_ITEMS, 16).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(plan.passes(), 2);
    assert_eq!(plan.table_words(), 3 * RADIX_BINS);
    assert_eq!(plan.spine_words(), plan.table().spine_words());
    assert_eq!(SortPlan::new(1, 9).map(|plan| plan.passes()), Ok(2));
    // A last pass of fewer bits reads those bits alone.
    let nine = SortPlan::new(1, 9).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((nine.digit_mask(0), nine.digit_mask(1)), (0xFF, 0x1));
    let full = SortPlan::new(1, 32).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(full.digit_mask(3), 0xFF);
    assert_eq!(
        SortPlan::new(1, 0),
        Err(KernelError::KeyBitsOutOfRange { key_bits: 0 })
    );
    assert_eq!(
        SortPlan::new(1, 33),
        Err(KernelError::KeyBitsOutOfRange { key_bits: 33 })
    );
}

/// The draws of a compaction are four words per record; records past the words are refused.
#[test]
fn a_compaction_counts_its_words() {
    let plan = CompactPlan::new(10).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((plan.marks_words(), plan.draw_words()), (10, 40));
    assert_eq!(
        CompactPlan::new(u32::MAX),
        Err(KernelError::TooLarge { capacity: u32::MAX })
    );
}
