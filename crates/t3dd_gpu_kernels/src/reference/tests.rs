//! The calculations on the processor, on cases worked by hand.

use super::*;

/// The exclusive sum of a few items, then the same items in two segments.
#[test]
fn exclusive_scan_restarts_at_each_head() {
    let items = [3, 1, 4, 1, 5, 9];
    let mut sums = [0; 6];
    exclusive_scan(&items, None, &mut sums);
    assert_eq!(sums, [0, 3, 4, 8, 9, 14]);
    let heads = [1, 0, 0, 1, 0, 0];
    exclusive_scan(&items, Some(&heads), &mut sums);
    assert_eq!(sums, [0, 3, 4, 0, 1, 6]);
}

/// Equal keys keep their order: the values say it.
#[test]
fn stable_sort_keeps_the_order_of_equal_keys() {
    let mut keys = [0x0102, 0x0001, 0x0302, 0x0001];
    let mut values = [0, 1, 2, 3];
    stable_sort_by_bits(&mut keys, Some(&mut values), 8);
    assert_eq!(values, [1, 3, 0, 2]);
    assert_eq!(keys, [0x0001, 0x0001, 0x0102, 0x0302]);
}

/// A record past the bound, or that draws nothing, is left out; the zeros follow the kept ones.
#[test]
fn compaction_keeps_the_records_that_draw() {
    let records = [
        0, 3, 1, 0, 0, // kept
        2, 3, 1, 0, 0, // pipeline past the bound
        1, 6, 0, 0, 0, // no instance
        1, 6, 2, 3, 4, // kept
    ];
    let mut draws = [7; 16];
    let mut pipelines = [7; 4];
    let kept = compact_args(&records, 2, &mut draws, Some(&mut pipelines), true);
    assert_eq!(kept, 2);
    assert_eq!(draws, [3, 1, 0, 0, 6, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(pipelines, [0, 1, 0, 0]);
}

/// The draws keep the places of their records: a record left out leaves zeros there. Fault to see
/// failing: the kept draws moved to the first places.
#[test]
fn encoding_keeps_each_draw_at_the_place_of_its_record() {
    let records = [
        2, 3, 1, 0, 0, // pipeline past the bound
        1, 6, 2, 3, 4, // drawn
        1, 6, 0, 0, 0, // no instance
    ];
    let mut draws = [7; 16];
    encode_args(&records, 2, &mut draws);
    assert_eq!(draws, [0, 0, 0, 0, 6, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
}
