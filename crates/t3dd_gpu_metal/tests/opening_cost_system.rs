//! The first series of `opening_cost_follows_the_objects_made` under the system's allocator
//! (`memory.allocator = system`, the allocator of iOS and Android by `auto`; `docs/design/gpu.md`
//! amendment 26 line 4): the opening and the closing of the layer's device under Metal at the
//! defaults, each in a fresh process, the median of twenty. Its time is said on the error output,
//! for the report of the lot: what the system's allocator gives at zero is not promised free.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod opening;

use opening::{Series, child_opening, fresh_series, spread};

t3dd_alloc::install_engine_allocator!(system);

/// The name of the test, which its children run.
const TEST: &str = "opening_cost_under_the_system_allocator";

#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn opening_cost_under_the_system_allocator() {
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
    let mut whole: Vec<_> = first.iter().map(|opening| opening.whole).collect();
    let mut less: Vec<_> = first.iter().map(|opening| opening.less_table()).collect();
    let (median, range) = spread(&mut whole);
    let (less_median, less_range) = spread(&mut less);
    eprintln!(
        "an opening and a closing of the layer's device under the system's allocator, defaults, \
         fresh process: median {median:?} (interquartile range {range:?}), less the boundary's \
         table {less_median:?} ({less_range:?})"
    );
}
