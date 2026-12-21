//! `opening_cost_follows_the_objects_made` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (b), measured
//! as `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4 asks): the opening and the closing of the layer's device under Metal, the
//! layer, the realization and the boundary together, under the engine's allocator (mimalloc), the
//! median of twenty in four series. (1) At the defaults, each in a fresh process, the first opening
//! of the process; (2) `gpu.objects.*` at their low bound, each in a fresh process; (3)
//! `gpu.objects.*` and `gpu.table.resource_slots` at their low bound, each in a fresh process; (4)
//! at the defaults, each opening right after the closing of the one before, in one process (under
//! the purge delay of mimalloc). The first two agree within the noise (twice the larger
//! interquartile range, DEC-103), once the boundary's flat table of the native objects is taken
//! out of each: what an opening costs follows the objects made, never the capacity, but for the
//! places of that table, which it writes at its opening (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
//! 6, DEC-306). Their time is not estimated apart but measured inside each opening it is counted
//! against (`t3dd_metal_bridge::take_table_time`): the series compared are each opening less its
//! own places, so that any other cost that follows the capacity (the rest of the boundary's
//! table, the table of the realization, the binding table, the epochs) still fails. Faults seen
//! failing: an array more that follows the capacity, written at the opening of the boundary out of
//! its table, and written by the table itself. The times are said on
//! the error output, for the report of the lot. Measured without debug assertions, in the step
//! `bridge-alloc`.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod opening;

use opening::{
    OPENINGS, Series, child_opening, fresh_series, metal_system, spread, spread_of, timed_opening,
};
use t3dd_gpu::conformance::NO_ADAPTER_AT_THE_FLOOR;

t3dd_alloc::install_engine_allocator!(mimalloc);

/// The name of the test, which its children run.
const TEST: &str = "opening_cost_follows_the_objects_made";

#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn opening_cost_follows_the_objects_made() {
    t3dd_alloc::say_installed_choice(ENGINE_ALLOCATOR);
    if child_opening() {
        return;
    }
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    let (Some([first, second, third]), Some((mut system, adapter))) = (
        fresh_series(
            TEST,
            [
                Series::Defaults,
                Series::LowObjects,
                Series::LowObjectsAndSlots,
            ],
        ),
        metal_system(),
    ) else {
        eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
        return;
    };
    let defaults = Series::Defaults.options();
    let mut fourth: Vec<_> = (0..OPENINGS)
        .map(|_| timed_opening(&mut system, adapter, &defaults))
        .collect();
    let (first_median, first_range) = spread_of(&first, |opening| opening.whole);
    let (first_table_median, _) = spread_of(&first, |opening| opening.table);
    let (first_less_median, first_less_range) = spread_of(&first, |opening| opening.less_table());
    let (second_median, second_range) = spread_of(&second, |opening| opening.whole);
    let (second_table_median, _) = spread_of(&second, |opening| opening.table);
    let (second_less_median, second_less_range) =
        spread_of(&second, |opening| opening.less_table());
    let (third_median, third_range) = spread_of(&third, |opening| opening.whole);
    let (fourth_median, fourth_range) = spread(&mut fourth);
    let noise = 2 * first_less_range.max(second_less_range);
    eprintln!(
        "an opening and a closing of the layer's device under mimalloc, median (interquartile \
         range): (1) defaults, fresh process {first_median:?} ({first_range:?}), the places of \
         the boundary's table {first_table_median:?}, less them {first_less_median:?} \
         ({first_less_range:?}); (2) gpu.objects.* low, fresh process {second_median:?} \
         ({second_range:?}), the places {second_table_median:?}, less them \
         {second_less_median:?} ({second_less_range:?}); (3) gpu.objects.* and \
         gpu.table.resource_slots low, fresh process {third_median:?} ({third_range:?}); (4) \
         defaults, reopened in one process {fourth_median:?} ({fourth_range:?}); noise {noise:?}"
    );
    assert!(
        first_less_median <= second_less_median + noise,
        "the opening, less the places of the boundary's table, follows the capacity: \
         {first_less_median:?} against {second_less_median:?}"
    );
}
