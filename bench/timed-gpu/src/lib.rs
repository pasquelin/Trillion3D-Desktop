//! What the measured programs of the benches of `t3dd_gpu` share, written once (README.md): the
//! graph of an image — the crate's node that encodes by blocks (`NativeEncodeTask`), then its
//! node that submits (`SubmitTask`) — each wrapped by a node of this crate that reads the clock
//! (`Instant`) an instant before and one after the crate's call, nothing between them: the plan
//! (`FrameTask::plan`), each call of the parts (`FrameTask::run`) and the submission
//! (`ExclusiveTask::run`). With it: the topology of the machine read on it (DEC-148), the options
//! of a device of P parts, the graph of a shape set up and run image after image ([`ImageGraph`]:
//! the threads checked, the scheduler of P parts, the thread attached, the graph installed; each
//! image's cases, bands lent and taken back, value of its own waited for), the last value
//! submitted, and the check of an image run as asked.
//!
//! Each program keeps what is its own: its device, its bands ([`Bands`]), its lots, which of these
//! times it reads. Served by `bench/gpu-plan/timed` (the plan, the parts and the submission, on the
//! reference backend) and `bench/gpu-encodage-copies/timed` (the parts, on Metal).

mod graph;
mod lots;

pub use graph::{Bands, GraphNames, ImageGraph, push};
pub use lots::{LotCounts, LotSums, Refused, play_lots, with_clock_step};
/// The name of a module, as [`graph_names!`] writes the module of a program's nodes: taken here, so
/// that a program that writes the macro needs no path of its own to it.
pub use t3dd_base::ModuleName;
/// The topology of the machine, read on it: that of every measured program of the scheduler
/// (`bench/timed-tasks`).
pub use timed_tasks::machine;

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use t3dd_gpu::{
    DeviceOptions, GpuDevice, GpuError, GpuPoolSettings, NativeEncodeTask, PassHeader,
    PassRecorder, PassRegion, SubmitTask,
};
use t3dd_tasks::{
    Choice, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphSlot, NodeKind, NodeSpec, PlanInput,
    RunInput, Scheduler, SchedulerConfig, TaskContext, TaskFault, WorkPlan,
};

/// Fixed (structure): one plan and one submission per image: the graph runs each node once.
pub const ONE_PER_IMAGE: u64 = 1;
/// Fixed (structure): the first number of pass: a pass is numbered from 1, one per band.
const FIRST_PASS: u32 = 1;

/// The copy pass of the band `band` on `device`, numbered from [`FIRST_PASS`], without a region:
/// the pass every program records a band in.
///
/// # Errors
///
/// The pass refused by the device, said so.
pub fn band_pass(device: &GpuDevice, band: u32) -> Result<PassRecorder<'_>, String> {
    let header = PassHeader::main(FIRST_PASS.saturating_add(band), PassRegion::without());
    device
        .begin_copy(&header)
        .map_err(|e| format!("a pass: {e}"))
}

/// Refuses, in the settings a command gives (`--params`), parts that do not divide the bands: the
/// plan shares equal bands in as many blocks as parts only then. The one check of every program.
pub fn parts_divide_bands(parts: u32, bands: u32) -> Result<(), String> {
    if bands.is_multiple_of(parts) {
        return Ok(());
    }
    Err(format!(
        "--params: the parts ({parts}) must divide the bands ({bands}): the plan shares equal \
         bands in as many blocks as parts only then"
    ))
}

/// What the wrapped nodes read of one image: written by the thread that plans, by the
/// participants that run the parts and by the thread that submits, read by the thread of the
/// program once the image ended.
#[derive(Default)]
pub(crate) struct Clocks {
    plan_ns: AtomicU64,
    plans: AtomicU64,
    blocks: AtomicU64,
    participants: AtomicU64,
    parts_ns: AtomicU64,
    part_calls: AtomicU64,
    submit_ns: AtomicU64,
    submits: AtomicU64,
}

/// What one image gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// The time of its plan, in ns.
    pub plan_ns: u64,
    /// Its plans: one when it ran as asked.
    pub plans: u64,
    /// The blocks its plan shared the bands in.
    pub blocks: u64,
    /// The participants its plan saw.
    pub participants: u64,
    /// The time of the calls of its parts, summed, in ns.
    pub parts_ns: u64,
    /// The calls of its parts.
    pub part_calls: u64,
    /// The time of its submission, in ns.
    pub submit_ns: u64,
    /// Its submissions: one when it ran as asked.
    pub submits: u64,
}

impl Clocks {
    /// What the image that just ended wrote, every counter set back to zero for the next.
    /// Acquire: the image's writes (release) before its end, which the wait of the run orders too.
    pub(crate) fn take(&self) -> Reading {
        Reading {
            plan_ns: self.plan_ns.swap(0, Ordering::Acquire),
            plans: self.plans.swap(0, Ordering::Acquire),
            blocks: self.blocks.swap(0, Ordering::Acquire),
            participants: self.participants.swap(0, Ordering::Acquire),
            parts_ns: self.parts_ns.swap(0, Ordering::Acquire),
            part_calls: self.part_calls.swap(0, Ordering::Acquire),
            submit_ns: self.submit_ns.swap(0, Ordering::Acquire),
            submits: self.submits.swap(0, Ordering::Acquire),
        }
    }
}

/// The nanoseconds of `took`, saturated.
pub fn nanos(took: Duration) -> u64 {
    u64::try_from(took.as_nanos()).unwrap_or(u64::MAX)
}

/// The crate's node that encodes, its plan and each call of its parts timed.
struct TimedEncode {
    inner: NativeEncodeTask,
    clocks: Arc<Clocks>,
}

impl FrameTask for TimedEncode {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        let start = Instant::now();
        let plan = self.inner.plan(input);
        let took = start.elapsed();
        // Release: read by the thread of the program after the end of the image.
        self.clocks
            .plan_ns
            .fetch_add(nanos(took), Ordering::Release);
        self.clocks.plans.fetch_add(1, Ordering::Release);
        self.clocks
            .blocks
            .store(u64::from(plan.blocks), Ordering::Release);
        self.clocks
            .participants
            .store(u64::from(input.participants), Ordering::Release);
        plan
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        let start = Instant::now();
        let ran = self.inner.run(ctx, blocks);
        let took = start.elapsed();
        self.clocks
            .parts_ns
            .fetch_add(nanos(took), Ordering::Release);
        self.clocks.part_calls.fetch_add(1, Ordering::Release);
        ran
    }

    fn finish(&self) {
        self.inner.finish();
    }
}

/// The crate's node that submits, its run timed.
struct TimedSubmit {
    inner: SubmitTask,
    clocks: Arc<Clocks>,
}

impl ExclusiveTask for TimedSubmit {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let start = Instant::now();
        let ran = self.inner.run(ctx, input);
        let took = start.elapsed();
        // Release: read by the thread of the program after the end of the image.
        self.clocks
            .submit_ns
            .fetch_add(nanos(took), Ordering::Release);
        self.clocks.submits.fetch_add(1, Ordering::Release);
        ran
    }
}

/// The scheduler of a shape: that of a bench (`timed_tasks::config`: `parts` workers of frame,
/// no worker of service, the probe off), and the service never helping the frame, as no worker of
/// service runs.
pub(crate) fn config(parts: u32) -> SchedulerConfig {
    SchedulerConfig {
        service_helps_frame: Choice::Off,
        ..timed_tasks::config(parts)
    }
}

/// Why `reading` is not an image as asked: `expected` blocks, one plan, one submission, and a call
/// of the parts at least.
pub(crate) fn not_as_asked(reading: &Reading, expected: u64) -> Option<String> {
    if reading.plans != ONE_PER_IMAGE {
        return Some(format!("{} plans, not one", reading.plans));
    }
    if reading.submits != ONE_PER_IMAGE {
        return Some(format!("{} submissions, not one", reading.submits));
    }
    if reading.blocks != expected {
        return Some(format!(
            "a plan of {} blocks, not {expected}: the image was refused, or shared in other parts \
             than asked",
            reading.blocks
        ));
    }
    if reading.part_calls == 0 {
        return Some("no call of the parts".to_owned());
    }
    None
}

/// Compiles, binds and installs the graph `graph` of an image of `device`, its two nodes of the
/// module `module`, wrapped by `clocks`. The device, opened by the program outside the module,
/// has its watcher started on `scheduler` (`GpuDevice::start_watch_on`), and the two nodes are
/// made through its gate of the image, as the module makes them: each image is run to its end
/// before the next, and the program lets the device go on its own thread after the last one.
pub(crate) fn install(
    scheduler: &Scheduler,
    device: &Arc<GpuDevice>,
    clocks: &Arc<Clocks>,
    (module, graph): (ModuleName, &'static str),
) -> Result<GraphSlot, String> {
    device
        .start_watch_on(scheduler)
        .map_err(|e| format!("the watcher of the device: {e}"))?;
    let access = device
        .image_access()
        .map_err(|e| format!("the gate of the image: {e}"))?;
    let encode = TimedEncode {
        inner: NativeEncodeTask::new(&access),
        clocks: Arc::clone(clocks),
    };
    let submit: Box<dyn ExclusiveTask> = Box::new(TimedSubmit {
        inner: SubmitTask::new(&access),
        clocks: Arc::clone(clocks),
    });
    let nodes = vec![
        NodeSpec::new("encode", module, NodeKind::Parallel(Box::new(encode))),
        NodeSpec::new("submit", module, NodeKind::Exclusive(submit)),
    ];
    timed_tasks::install(scheduler, graph, nodes, "an image")
}

/// The options of a device of `parts` parts: the declared defaults of the crate built, but the
/// cases of image made at its opening, one per part at least (`gpu.pools.image_cases`, whose rule
/// in the module is the workers that encode), and the reserves a queue holds raised, when the
/// default is under it, to the floor those cases ask by the crate's own check
/// (`DeviceOptions::image_case_bound`, `gpu.pools.max_per_queue`). No service point of the module
/// makes the cases a growth of the workers asks, and the plan never shares an image in more parts
/// than cases were taken.
pub fn options_for(parts: u32) -> Result<DeviceOptions, String> {
    let refused = |e: GpuError| format!("the options of the device: {e}");
    let mut options = DeviceOptions::default();
    options.tapes.pools.image_cases = options.tapes.pools.image_cases.max(parts);
    match options.image_case_bound() {
        Ok(_) => {}
        Err(GpuError::SettingOutOfRange { key, lowest, .. })
            if key == GpuPoolSettings::MAX_PER_QUEUE.name() =>
        {
            options.tapes.pools.max_per_queue = u32::try_from(lowest)
                .map_err(|_| format!("{key}: its floor {lowest} is past 32 bits"))?;
        }
        Err(e) => return Err(refused(e)),
    }
    options.image_case_bound().map_err(refused)?;
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The word the commands of the benches check their settings with
    /// (`bench_runner::WORD_BYTES`) is the word of a fill and of a copy of the crate of the
    /// current tree. Held by a test, which only the current tree builds, never by the program:
    /// the frame of two builds builds it also against a reference older than `FILL_ALIGN`.
    #[test]
    fn the_word_of_the_benches_is_the_word_of_a_fill() {
        assert_eq!(bench_runner::WORD_BYTES, t3dd_gpu::FILL_ALIGN);
    }

    #[test]
    fn an_image_not_as_asked_is_refused() {
        let good = Reading {
            plan_ns: 1,
            plans: 1,
            blocks: 8,
            participants: 8,
            parts_ns: 1,
            part_calls: 8,
            submit_ns: 1,
            submits: 1,
        };
        assert_eq!(not_as_asked(&good, 8), None);
        assert!(not_as_asked(&Reading { plans: 2, ..good }, 8).is_some());
        assert!(not_as_asked(&Reading { submits: 0, ..good }, 8).is_some());
        assert!(not_as_asked(&Reading { blocks: 0, ..good }, 8).is_some());
        assert!(not_as_asked(&Reading { blocks: 7, ..good }, 8).is_some());
        assert!(
            not_as_asked(
                &Reading {
                    part_calls: 0,
                    ..good
                },
                8
            )
            .is_some()
        );
    }

    /// The scheduler of a shape runs P workers of frame and none of service, the probe off.
    #[test]
    fn the_scheduler_of_a_shape_runs_its_parts_alone() {
        let parts = 3;
        let config = config(parts);
        assert_eq!(config.frame_workers, t3dd_tasks::Count::Set(parts));
        assert_eq!(
            config.service_workers,
            t3dd_tasks::Count::Set(timed_tasks::NO_SERVICE_WORKER)
        );
        assert_eq!(config.service_helps_frame, Choice::Off);
        assert!(!config.throttle.probe);
    }

    /// The options of P parts take P cases of image at least, and pass the crate's own check.
    #[test]
    fn the_options_of_p_parts_hold_p_cases() {
        let parts = 8;
        let options = options_for(parts).unwrap_or_else(|e| panic!("{e}"));
        assert!(options.tapes.pools.image_cases >= parts);
        assert!(options.image_case_bound().is_ok());
    }

    /// A reading taken sets every counter back to zero.
    #[test]
    fn a_reading_taken_starts_the_next_from_zero() {
        let clocks = Clocks::default();
        clocks.plans.store(1, Ordering::Release);
        clocks.parts_ns.store(5, Ordering::Release);
        assert_eq!(clocks.take().parts_ns, 5);
        let next = clocks.take();
        assert_eq!((next.plans, next.parts_ns), (0, 0));
    }
}
