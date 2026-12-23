//! What the two tests of the cost of an opening share (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4,
//! the criterion in four series): the opening and the closing of the layer's device under Metal
//! (the layer, the realization and the boundary together), timed, each in a fresh process when the
//! series asks it. The test relaunches its own binary, on its own name, with the series in the
//! variable `T3DD_OPENING_SERIES` and its own process number in `T3DD_OPENING_PARENT` (a series
//! left exported in a terminal makes no child): the child opens and closes once and says on its
//! output its time, and the time the places of the boundary's table of the native objects took
//! inside it to be written and closed (`t3dd_metal_bridge::take_table_time`, under the option
//! `table-measure` of the dev-dependency): the allowance of
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! line 6 (DEC-306), measured in the opening it is counted against, and bounded to the one part of
//! the table that follows the capacity and is written; the rest of the table is not excused.

use core::time::Duration;
use std::process::Command;
use std::time::Instant;

use t3dd_gpu::conformance::auto_adapter;
use t3dd_gpu::{
    AdapterId, DeviceOptions, GpuError, GpuHandleSettings, GpuSystem, GpuTableSettings,
};

/// The openings of each series (the median of twenty, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4).
pub const OPENINGS: usize = 20;
/// The variable that makes a run of the test a child: the series it opens once.
const CHILD: &str = "T3DD_OPENING_SERIES";
/// The variable that names the process that launched a child: a series left exported in a
/// terminal, without it or under another number, never makes a run a child.
const PARENT: &str = "T3DD_OPENING_PARENT";
/// What the child writes before its time, in nanoseconds.
const SAID: &str = "opening-and-closing-ns ";
/// What the child writes before the time of the boundary's table inside it, in nanoseconds.
const TABLE_SAID: &str = "boundary-table-ns ";

/// One opening and closing, timed in a fresh process.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    /// The opening and the closing.
    pub whole: Duration,
    /// The writing and the closing of the places of the boundary's table of the native objects
    /// inside them.
    pub table: Duration,
}

impl Opening {
    /// The opening and the closing, less the places of the boundary's table.
    pub fn less_table(self) -> Duration {
        self.whole.saturating_sub(self.table)
    }
}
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
    match auto_adapter(&t3dd_gpu_metal::REALIZATION) {
        Ok(chosen) => Some(chosen),
        Err(GpuError::NoUsableAdapter { .. }) => None,
        Err(error) => panic!("the adapters of Metal are listed and one is chosen: {error:?}"),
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

/// The series a run opens as a child: the one `series` names, only when `parent` names the
/// process `launched_by` that launched it.
pub fn child_series(
    series: Option<String>,
    parent: Option<String>,
    launched_by: u32,
) -> Option<String> {
    let parent = parent?.parse::<u32>().ok()?;
    if parent != launched_by {
        return None;
    }
    series
}

/// When this run is a child: opens and closes once, says the time and the time of the places of
/// the boundary's table inside it, and gives true.
pub fn child_opening() -> bool {
    let Some(name) = child_series(
        std::env::var(CHILD).ok(),
        std::env::var(PARENT).ok(),
        std::os::unix::process::parent_id(),
    ) else {
        return false;
    };
    let series = Series::named(&name).unwrap_or_else(|| panic!("no series named {name:?}"));
    match metal_system() {
        Some((mut system, adapter)) => {
            // The count set back to zero: the process made no table before this opening.
            let _ = t3dd_metal_bridge::take_table_time();
            let time = timed_opening(&mut system, adapter, &series.options());
            let table = t3dd_metal_bridge::take_table_time();
            println!("{SAID}{} {TABLE_SAID}{}", time.as_nanos(), table.as_nanos());
        }
        None => println!("{SKIPPED}"),
    }
    true
}

/// The times of each of `series`, each opening in a fresh process: the binary of this test
/// relaunched on the test `test`, [`OPENINGS`] times per series. The series take their turns one
/// opening at a time, the first of a turn moving by one each turn, so that a load of the machine
/// that comes and goes weighs on each alike and the medians compared stay comparable. `None` on a
/// machine without an adapter at the floor.
pub fn fresh_series<const N: usize>(test: &str, series: [Series; N]) -> Option<[Vec<Opening>; N]> {
    let binary =
        std::env::current_exe().unwrap_or_else(|error| panic!("the binary of the test: {error}"));
    let mut openings: [Vec<Opening>; N] = core::array::from_fn(|_| Vec::with_capacity(OPENINGS));
    for turn in 0..OPENINGS {
        // The series that opens the turn moves by one each turn, so that no place in the turn
        // (the first after a pause, the last of a burst) favours the same series every time.
        for step in 0..N {
            let place = (turn + step) % N;
            openings[place].push(fresh_opening(&binary, test, series[place])?);
        }
    }
    Some(openings)
}

/// One opening of `series` in a fresh process, `None` on a machine without an adapter at the floor.
fn fresh_opening(binary: &std::path::Path, test: &str, series: Series) -> Option<Opening> {
    let output = Command::new(binary)
        .args([
            test,
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, series.name())
        .env(PARENT, std::process::id().to_string())
        .output()
        .unwrap_or_else(|error| panic!("the child runs: {error}"));
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the child of {series:?}: {said}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    if said.contains(SKIPPED) {
        return None;
    }
    let read = |what: &str| {
        said.lines()
            .find_map(|line| line.split_once(what))
            .and_then(|(_, nanos)| nanos.split_whitespace().next()?.parse::<u64>().ok())
            .map(Duration::from_nanos)
            .unwrap_or_else(|| panic!("the child says {what:?}: {said}"))
    };
    Some(Opening {
        whole: read(SAID),
        table: read(TABLE_SAID),
    })
}

/// The median and the interquartile range of `times`.
pub fn spread(times: &mut [Duration]) -> (Duration, Duration) {
    times.sort_unstable();
    let last = times.len().saturating_sub(1);
    let quartile = |part: usize| times[last * part / 4];
    (quartile(2), quartile(3).saturating_sub(quartile(1)))
}

/// The median and the interquartile range of one part of each opening of `series`.
pub fn spread_of(series: &[Opening], part: fn(Opening) -> Duration) -> (Duration, Duration) {
    let mut times: Vec<Duration> = series.iter().copied().map(part).collect();
    spread(&mut times)
}
