//! The first series of `opening_cost_follows_the_objects_made` under the system's allocator
//! (`memory.allocator = system`, the allocator of iOS and Android by `auto`; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4): the opening and the closing of the layer's device under Metal at the
//! defaults, each in a fresh process, the median of twenty. Its time is said on the error output,
//! for the report of the lot: what the system's allocator gives at zero is not promised free.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod opening;

use opening::{Series, child_opening, child_series, fresh_series, spread_of};
use t3dd_gpu::conformance::NO_ADAPTER_AT_THE_FLOOR;

t3dd_alloc::install_engine_allocator!(system);

/// The name of the test, which its children run.
const TEST: &str = "opening_cost_under_the_system_allocator";

#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn opening_cost_under_the_system_allocator() {
    t3dd_alloc::say_installed_choice(ENGINE_ALLOCATOR);
    if child_opening() {
        return;
    }
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    let Some([first]) = fresh_series(TEST, [Series::Defaults]) else {
        eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
        return;
    };
    let (median, range) = spread_of(&first, |opening| opening.whole);
    let (less_median, less_range) = spread_of(&first, |opening| opening.less_table());
    eprintln!(
        "an opening and a closing of the layer's device under the system's allocator, defaults, \
         fresh process: median {median:?} (interquartile range {range:?}), less the boundary's \
         table {less_median:?} ({less_range:?})"
    );
}

/// A series left exported in a terminal never makes a run a child: only the number of the
/// process that launched it does. Fault seen failing: the test took itself for a child, opened
/// once and passed without checking anything.
#[test]
fn a_series_left_exported_never_makes_a_child() {
    let series = || Some("defaults".to_owned());
    assert_eq!(child_series(series(), None, 7), None);
    assert_eq!(child_series(series(), Some("6".to_owned()), 7), None);
    assert_eq!(child_series(series(), Some("seven".to_owned()), 7), None);
    assert_eq!(
        child_series(series(), Some("7".to_owned()), 7),
        Some("defaults".to_owned())
    );
}
