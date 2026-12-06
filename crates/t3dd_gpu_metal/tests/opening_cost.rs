//! `opening_cost_follows_the_objects_made` (`docs/design/gpu.md` amendment 20 line 9 (b), measured
//! as amendment 26 line 4 asks): the opening and the closing of the layer's device under Metal, the
//! layer, the realization and the boundary together, under the engine's allocator (mimalloc), the
//! median of twenty in four series. (1) At the defaults, each in a fresh process, the first opening
//! of the process; (2) `gpu.objects.*` at their low bound, each in a fresh process; (3)
//! `gpu.objects.*` and `gpu.table.resource_slots` at their low bound, each in a fresh process; (4)
//! at the defaults, each opening right after the closing of the one before, in one process (under
//! the purge delay of mimalloc). The first two agree within the noise (twice the larger
//! interquartile range, DEC-103): what an opening costs follows the objects made, never the
//! capacity. The times are said on the error output, for the report of the lot. Measured without
//! debug assertions, in the step `bridge-alloc`.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod opening;

use opening::{OPENINGS, Series, child_opening, fresh_series, metal_system, spread, timed_opening};

t3dd_alloc::install_engine_allocator!(mimalloc);

/// The name of the test, which its children run.
const TEST: &str = "opening_cost_follows_the_objects_made";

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
    let Some(mut first) = fresh_series(TEST, Series::Defaults) else {
        eprintln!("skipped: no adapter of this machine meets the floor");
        return;
    };
    let (Some(mut second), Some(mut third), Some((mut system, adapter))) = (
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
    let (first_median, first_range) = spread(&mut first);
    let (second_median, second_range) = spread(&mut second);
    let (third_median, third_range) = spread(&mut third);
    let (fourth_median, fourth_range) = spread(&mut fourth);
    let noise = 2 * first_range.max(second_range);
    eprintln!(
        "an opening and a closing of the layer's device under mimalloc, median (interquartile \
         range): (1) defaults, fresh process {first_median:?} ({first_range:?}); (2) gpu.objects.* \
         low, fresh process {second_median:?} ({second_range:?}); (3) gpu.objects.* and \
         gpu.table.resource_slots low, fresh process {third_median:?} ({third_range:?}); (4) \
         defaults, reopened in one process {fourth_median:?} ({fourth_range:?}); noise of (1) and \
         (2) {noise:?}"
    );
    assert!(
        first_median <= second_median + noise,
        "the opening follows the capacity: {first_median:?} against {second_median:?}"
    );
}
