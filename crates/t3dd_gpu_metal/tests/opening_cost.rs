//! `opening_cost_follows_the_objects_made` (`docs/design/gpu.md` amendment 20 line 9 (b), measured
//! as amendment 26 line 4 asks): the opening and the closing of the layer's device under Metal, the
//! layer, the realization and the boundary together, under the engine's allocator (mimalloc), the
//! median of twenty in four series. (1) At the defaults, each in a fresh process, the first opening
//! of the process; (2) `gpu.objects.*` at their low bound, each in a fresh process; (3)
//! `gpu.objects.*` and `gpu.table.resource_slots` at their low bound, each in a fresh process; (4)
//! at the defaults, each opening right after the closing of the one before, in one process (under
//! the purge delay of mimalloc). The first two agree within the noise (twice the larger
//! interquartile range, DEC-103), past one allowance alone: what an opening costs follows the
//! objects made, never the capacity, but for the flat table of the boundary, which makes its
//! arrays and writes its places at its opening (`docs/design/gpu.md` amendment 33, DEC-306). The
//! allowance is measured on the machine, not written: the median of twenty makings and lettings
//! go, each in a fresh process, of what that table makes for the places it holds more at the
//! defaults than at the low bound (its arrays at zero, its stock of ranks, its places of 16 bytes
//! written), its spread counted in the noise. The times are said on the error output, for
//! the report of the lot. Measured without debug assertions, in the step `bridge-alloc`.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod opening;

use opening::{
    OPENINGS, PLACES, Series, child_opening, fresh_runs, fresh_series, metal_system, spread,
    timed_opening,
};
use t3dd_gpu::{AdapterId, GpuSystem};

t3dd_alloc::install_engine_allocator!(mimalloc);

/// The name of the test, which its children run.
const TEST: &str = "opening_cost_follows_the_objects_made";

/// The places the table of the native objects of the boundary holds more at the defaults than
/// with `gpu.objects.*` at their low bound: the sums of the five limits of `gpu.objects.*` as the
/// device of `adapter` resolves them (the capacity the boundary's `OpenOptions` receive), the
/// device opened once for its profile.
fn more_boundary_places(system: &mut GpuSystem, adapter: AdapterId) -> usize {
    let device = system
        .open(adapter, &Series::Defaults.options())
        .unwrap_or_else(|error| panic!("the device opens: {error:?}"));
    let profile = device.capabilities().profile();
    let places = |series: Series| {
        let sizes = series
            .options()
            .objects
            .sizes(profile)
            .unwrap_or_else(|error| panic!("the sizes of {series:?}: {error:?}"));
        [
            sizes.max_buffers,
            sizes.max_textures,
            sizes.max_pipelines,
            sizes.max_accels,
            sizes.max_heaps,
        ]
        .into_iter()
        .map(|limit| usize::try_from(limit).unwrap_or(usize::MAX))
        .fold(0, usize::saturating_add)
    };
    places(Series::Defaults).saturating_sub(places(Series::LowObjects))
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
    let more_places = more_boundary_places(&mut system, adapter);
    let mut written = fresh_runs(TEST, PLACES, &more_places.to_string())
        .unwrap_or_else(|| panic!("a child that writes places is never skipped"));
    let defaults = Series::Defaults.options();
    let mut fourth: Vec<_> = (0..OPENINGS)
        .map(|_| timed_opening(&mut system, adapter, &defaults))
        .collect();
    let (first_median, first_range) = spread(&mut first);
    let (second_median, second_range) = spread(&mut second);
    let (third_median, third_range) = spread(&mut third);
    let (fourth_median, fourth_range) = spread(&mut fourth);
    let (written_median, written_range) = spread(&mut written);
    let noise = 2 * first_range.max(second_range).max(written_range);
    eprintln!(
        "an opening and a closing of the layer's device under mimalloc, median (interquartile \
         range): (1) defaults, fresh process {first_median:?} ({first_range:?}); (2) gpu.objects.* \
         low, fresh process {second_median:?} ({second_range:?}); (3) gpu.objects.* and \
         gpu.table.resource_slots low, fresh process {third_median:?} ({third_range:?}); (4) \
         defaults, reopened in one process {fourth_median:?} ({fourth_range:?}); the allowance, \
         {more_places} places of the boundary made and let go in a fresh process, \
         {written_median:?} ({written_range:?}); noise {noise:?}"
    );
    assert!(
        first_median <= second_median + written_median + noise,
        "the opening follows the capacity: {first_median:?} against {second_median:?} and the \
         allowance {written_median:?}"
    );
}
