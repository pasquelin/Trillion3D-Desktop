//! What the two tests of the cost of an opening share (`docs/design/gpu.md` amendment 26 line 4,
//! the criterion in four series): the opening and the closing of the layer's device under Metal
//! (the layer, the realization and the boundary together), timed, each in a fresh process when the
//! series asks it. The test relaunches its own binary, on its own name, with the series in the
//! variable `T3DD_OPENING_SERIES`: the child opens and closes once and says its time on its
//! output. With the variable `T3DD_OPENING_PLACES` instead, the child makes and lets go of what
//! the flat table of the boundary makes for the number of places the parent asks (the places the
//! table holds more at the defaults of `gpu.objects.*` than at their low bound, not all of them):
//! its arrays of words at zero, by the same maker of `t3dd_alloc`, the links of its stock of
//! ranks, and its places of 16 bytes written one by one; it says that time, the allowance of
//! `docs/design/gpu.md` amendment 33 (DEC-306).

use core::mem::size_of;
use core::time::Duration;
use std::process::Command;
use std::time::Instant;

use t3dd_gpu::{
    AdapterChoice, AdapterId, BackendOptions, DeviceOptions, GpuError, GpuHandleSettings,
    GpuSystem, GpuTableSettings,
};

/// The openings of each series (the median of twenty, `docs/design/gpu.md` amendment 26 line 4).
pub const OPENINGS: usize = 20;
/// The variable that makes a run of the test a child: the series it opens once.
const CHILD: &str = "T3DD_OPENING_SERIES";
/// The variable that makes a run of the test a child that writes places: how many.
pub const PLACES: &str = "T3DD_OPENING_PLACES";
/// Fixed (test): what each word of a place written by [`make_places`] holds: not zero, so that
/// the allocator cannot give the memory already zeroed without writing it, as the boundary's
/// places (a word and an empty object) are written one by one.
const PLACE_FILL: u64 = u64::MAX;
/// The words of 64 bits of a place of the table of the boundary, from its own layout
/// (`t3dd_metal_bridge::TABLE_PLACE_BYTES`, held to the table by a test of the boundary).
const PLACE_WORDS: usize = t3dd_metal_bridge::TABLE_PLACE_BYTES / size_of::<u64>();
/// What the child writes before its time, in nanoseconds.
const SAID: &str = "opening-and-closing-ns ";
/// What the child writes on a machine without an adapter at the floor.
const SKIPPED: &str = "opening-skipped";

/// The options of a series.
#[derive(Clone, Copy, Debug)]
pub enum Series {
    /// Every setting at its default.
    Defaults,
    /// `gpu.objects.*` at their low bound.
    LowObjects,
    /// `gpu.objects.*` and `gpu.table.resource_slots` at their low bound.
    LowObjectsAndSlots,
}

impl Series {
    /// Its name, in the variable of the child.
    const fn name(self) -> &'static str {
        match self {
            Self::Defaults => "defaults",
            Self::LowObjects => "low-objects",
            Self::LowObjectsAndSlots => "low-objects-and-slots",
        }
    }

    /// The series named `name`.
    fn named(name: &str) -> Option<Self> {
        [Self::Defaults, Self::LowObjects, Self::LowObjectsAndSlots]
            .into_iter()
            .find(|series| series.name() == name)
    }

    /// The options of the device it opens.
    pub fn options(self) -> DeviceOptions {
        let mut options = DeviceOptions::default();
        if matches!(self, Self::LowObjects | Self::LowObjectsAndSlots) {
            let objects = &mut options.objects.objects;
            let low = *GpuHandleSettings::MAX_BUFFERS_RANGE.start();
            objects.max_buffers = Some(low);
            objects.max_textures = Some(*GpuHandleSettings::MAX_TEXTURES_RANGE.start());
            objects.max_pipelines = *GpuHandleSettings::MAX_PIPELINES_RANGE.start();
            objects.max_accels = *GpuHandleSettings::MAX_ACCELS_RANGE.start();
            objects.max_heaps = Some(*GpuHandleSettings::MAX_HEAPS_RANGE.start());
        }
        if matches!(self, Self::LowObjectsAndSlots) {
            options.objects.table.resource_slots =
                Some(*GpuTableSettings::RESOURCE_SLOTS_RANGE.start());
        }
        options
    }
}

/// The system of Metal and the adapter `auto` chooses; `None` on a machine without an adapter
/// at the floor, and only then: any other refusal fails the test.
pub fn metal_system() -> Option<(GpuSystem, AdapterId)> {
    let system = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())
        .and_then(|backend| GpuSystem::new(backend, None))
        .unwrap_or_else(|error| panic!("the adapters of Metal are listed: {error:?}"));
    match system.choose(AdapterChoice::Auto, false, None) {
        Ok(adapter) => Some((system, adapter)),
        Err(GpuError::NoUsableAdapter { .. }) => None,
        Err(error) => panic!("an adapter is chosen: {error:?}"),
    }
}

/// One opening and closing of the device of `system` on `adapter` under `options`.
pub fn timed_opening(
    system: &mut GpuSystem,
    adapter: AdapterId,
    options: &DeviceOptions,
) -> Duration {
    let began = Instant::now();
    let device = system.open(adapter, options);
    assert!(device.is_ok(), "the device opens: {:?}", device.err());
    drop(device);
    began.elapsed()
}

/// Makes what the flat table of the boundary makes for `places` places
/// (`docs/design/gpu.md` amendment 26 line 4 (e), amendment 33): its arrays of words at zero, by
/// the maker of `t3dd_alloc` the table uses, the stock of its ranks, and its places of 16 bytes
/// written in a memory asked now; then lets go of all of it: the time of both.
fn make_places(places: usize) -> Duration {
    let ranks = u32::try_from(places).unwrap_or_else(|_| panic!("{places} places past a rank"));
    let began = Instant::now();
    let words: Vec<_> = (0..t3dd_metal_bridge::TABLE_WORDS_AT_ZERO)
        .map(|_| {
            t3dd_alloc::zeroed_atomics_u64(places).unwrap_or_else(|refused| panic!("{refused:?}"))
        })
        .collect();
    let half_words: Vec<_> = (0..t3dd_metal_bridge::TABLE_HALF_WORDS_AT_ZERO)
        .map(|_| {
            t3dd_alloc::zeroed_atomics_u32(places).unwrap_or_else(|refused| panic!("{refused:?}"))
        })
        .collect();
    let stock =
        t3dd_collections::RankStock::new(ranks).unwrap_or_else(|refused| panic!("{refused:?}"));
    let written = vec![PLACE_FILL; places.saturating_mul(PLACE_WORDS)];
    drop(std::hint::black_box((words, half_words, stock, written)));
    began.elapsed()
}

/// When this run is a child: opens and closes once, or writes the places asked, says the time,
/// and gives true.
pub fn child_opening() -> bool {
    if let Some(places) = std::env::var(PLACES)
        .ok()
        .and_then(|places| places.parse::<usize>().ok())
    {
        println!("{SAID}{}", make_places(places).as_nanos());
        return true;
    }
    let Ok(name) = std::env::var(CHILD) else {
        return false;
    };
    let series = Series::named(&name).unwrap_or_else(|| panic!("no series named {name:?}"));
    match metal_system() {
        Some((mut system, adapter)) => {
            let time = timed_opening(&mut system, adapter, &series.options());
            println!("{SAID}{}", time.as_nanos());
        }
        None => println!("{SKIPPED}"),
    }
    true
}

/// The times of `series`, each opening in a fresh process: the binary of this test relaunched on
/// the test `test`. `None` on a machine without an adapter at the floor.
pub fn fresh_series(test: &str, series: Series) -> Option<Vec<Duration>> {
    fresh_runs(test, CHILD, series.name())
}

/// The times of twenty children, the binary of this test relaunched on the test `test` with the
/// variable `variable` at `value`. `None` if a child says the machine has no adapter at the
/// floor.
pub fn fresh_runs(test: &str, variable: &str, value: &str) -> Option<Vec<Duration>> {
    let binary =
        std::env::current_exe().unwrap_or_else(|error| panic!("the binary of the test: {error}"));
    let mut times = Vec::with_capacity(OPENINGS);
    for _ in 0..OPENINGS {
        let output = Command::new(&binary)
            .args([
                test,
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(variable, value)
            .output()
            .unwrap_or_else(|error| panic!("the child runs: {error}"));
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "the child {variable}={value}: {said}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if said.contains(SKIPPED) {
            return None;
        }
        let nanos = said
            .lines()
            .find_map(|line| line.split_once(SAID))
            .and_then(|(_, nanos)| nanos.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or_else(|| panic!("the child says its time: {said}"));
        times.push(Duration::from_nanos(nanos));
    }
    Some(times)
}

/// The median and the interquartile range of `times`.
pub fn spread(times: &mut [Duration]) -> (Duration, Duration) {
    times.sort_unstable();
    let last = times.len().saturating_sub(1);
    let quartile = |part: usize| times[last * part / 4];
    (quartile(2), quartile(3).saturating_sub(quartile(1)))
}
