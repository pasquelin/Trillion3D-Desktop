//! `opening_cost_follows_the_objects_made` (`docs/design/gpu.md` amendment 20 line 9 (b), measured
//! as amendment 26 line 4 asks): the opening and the closing of the layer's device under Metal, the
//! layer, the realization and the boundary together, under the engine's allocator (mimalloc), the
//! median of twenty in four series. (1) At the defaults, each in a fresh process, the first opening
//! of the process; (2) `gpu.objects.*` at their low bound, each in a fresh process; (3)
//! `gpu.objects.*` and `gpu.table.resource_slots` at their low bound, each in a fresh process; (4)
//! at the defaults, each opening right after the closing of the one before, in one process (under
//! the purge delay of mimalloc). The first two agree within the noise (twice the larger
//! interquartile range, DEC-103), once the boundary's flat table of the native objects is taken
//! out of each: what an opening costs follows the objects made, never the capacity, but for that
//! table, which makes its arrays and writes its places at its opening (`docs/design/gpu.md`
//! amendment 33 line 6, DEC-306). Its time is not estimated apart but measured inside each
//! opening it is counted against (`t3dd_metal_bridge::take_table_time`): the series compared
//! are each opening less its own table, so that any other cost that follows the capacity (the
//! table of the realization, the binding table, the epochs) still fails. The times are said on
//! the error output, for the report of the lot. Measured without debug assertions, in the step
//! `bridge-alloc`.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod opening;

use core::time::Duration;

use opening::{
    OPENINGS, Opening, Series, child_opening, fresh_series, metal_system, spread, timed_opening,
};

t3dd_alloc::install_engine_allocator!(mimalloc);

/// The name of the test, which its children run.
const TEST: &str = "opening_cost_follows_the_objects_made";

/// The wholes and the openings less their table of a series.
fn parts(series: &[Opening]) -> (Vec<Duration>, Vec<Duration>, Vec<Duration>) {
    (
        series.iter().map(|opening| opening.whole).collect(),
        series.iter().map(|opening| opening.table).collect(),
        series.iter().map(|opening| opening.less_table()).collect(),
    )
}

#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn opening_cost_follows_the_objects_made() {
    if child_opening() {
        return;
    }
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    let Some(first) = fresh_series(TEST, Series::Defaults) else {
        eprintln!("skipped: no adapter of this machine meets the floor");
        return;
    };
    let (Some(second), Some(third), Some((mut system, adapter))) = (
        fresh_series(TEST, Series::LowObjects),
        fresh_series(TEST, Series::LowObjectsAndSlots),
        metal_system(),
    ) else {
        eprintln!("skipped: no adapter of this machine meets the floor");
        return;
    };
    let defaults = Series::Defaults.options();
    let mut fourth: Vec<_> = (0..OPENINGS)
        .map(|_| timed_opening(&mut system, adapter, &defaults))
        .collect();
    let (mut first_whole, mut first_table, mut first_less) = parts(&first);
    let (mut second_whole, mut second_table, mut second_less) = parts(&second);
    let (mut third_whole, _, _) = parts(&third);
    let (first_median, first_range) = spread(&mut first_whole);
    let (first_table_median, _) = spread(&mut first_table);
    let (first_less_median, first_less_range) = spread(&mut first_less);
    let (second_median, second_range) = spread(&mut second_whole);
    let (second_table_median, _) = spread(&mut second_table);
    let (second_less_median, second_less_range) = spread(&mut second_less);
    let (third_median, third_range) = spread(&mut third_whole);
    let (fourth_median, fourth_range) = spread(&mut fourth);
    let noise = 2 * first_less_range.max(second_less_range);
    eprintln!(
        "an opening and a closing of the layer's device under mimalloc, median (interquartile \
         range): (1) defaults, fresh process {first_median:?} ({first_range:?}), the boundary's \
         table {first_table_median:?}, less it {first_less_median:?} ({first_less_range:?}); (2) \
         gpu.objects.* low, fresh process {second_median:?} ({second_range:?}), the table \
         {second_table_median:?}, less it {second_less_median:?} ({second_less_range:?}); (3) \
         gpu.objects.* and gpu.table.resource_slots low, fresh process {third_median:?} \
         ({third_range:?}); (4) defaults, reopened in one process {fourth_median:?} \
         ({fourth_range:?}); noise {noise:?}"
    );
    assert!(
        first_less_median <= second_less_median + noise,
        "the opening, less the boundary's table, follows the capacity: {first_less_median:?} \
         against {second_less_median:?}"
    );
}
