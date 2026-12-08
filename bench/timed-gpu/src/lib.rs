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

pub use graph::{Bands, GraphNames, ImageGraph, last_submitted, push, threads_fit};

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::ModuleName;
use t3dd_gpu::{DeviceOptions, GpuDevice, GpuError, GpuPoolSettings, NativeEncodeTask, SubmitTask};
use t3dd_tasks::{
    AttachedThread, Band, Choice, Count, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphSlot,
    GraphSpec, NodeKind, NodeSpec, PlanInput, RunInput, RunOutcome, RunWait, Scheduler,
    SchedulerConfig, TaskContext, TaskFault, ThrottleConfig, VersionBase, WorkPlan,
};
use t3dd_topology::CpuTopology;

/// Fixed (structure): one plan and one submission per image: the graph runs each node once.
pub const ONE_PER_IMAGE: u64 = 1;
/// Fixed (structure): no worker of service: the graph of an image runs on the workers of frame,
/// and nothing of the module serves between two images on the scheduler.
pub(crate) const NO_SERVICE_WORKER: u32 = 0;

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

/// The topology of the machine, read on it (DEC-148), with the line and the page the memory of
/// the engine reads: the line read, else the alignment the engine is compiled with.
pub fn machine() -> Result<CpuTopology, String> {
    let memory =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let line = memory
        .cache_line_bytes
        .unwrap_or(t3dd_alloc::CACHE_ALIGNMENT_BYTES);
    t3dd_topology::read_topology(
        line,
        memory.page_bytes,
        SchedulerConfig::default().same_level_ratio,
    )
    .map_err(|e| format!("the topology of the machine: {e}"))
}

/// The scheduler of a shape: `parts` workers of frame, no worker of service, the probe off; the
/// rest at the declared defaults of `t3dd_tasks`.
pub(crate) fn config(parts: u32) -> SchedulerConfig {
    let defaults = SchedulerConfig::default();
    SchedulerConfig {
        frame_workers: Count::Set(parts),
        service_workers: Count::Set(NO_SERVICE_WORKER),
        service_helps_frame: Choice::Off,
        throttle: ThrottleConfig {
            probe: false,
            ..defaults.throttle
        },
        ..defaults
    }
}

/// Why `reading` is not an image as asked: `expected` blocks, one plan, one submission, and a call
/// of the parts at least.
pub fn not_as_asked(reading: &Reading, expected: u64) -> Option<String> {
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

/// Runs the graph of `slot` once, in the band of a frame, to its end: a run that does not end
/// done stops the shape.
pub(crate) fn run_once(me: &mut AttachedThread, slot: GraphSlot) -> Result<(), String> {
    let ticket = me
        .run_graph(slot, Band::Frame, VersionBase(0))
        .map_err(|e| format!("a run of the image: {e}"))?;
    loop {
        match me.wait(ticket) {
            Ok(RunWait::Finished(RunOutcome::Done)) => return Ok(()),
            Ok(RunWait::Finished(other)) => return Err(format!("an image ended so: {other:?}")),
            Ok(RunWait::NotYet) => {}
            Err(e) => return Err(format!("the wait of an image: {e}")),
        }
    }
}

/// Compiles, binds and installs the graph `graph` of an image of `device`, its two nodes of the
/// module `module`, wrapped by `clocks`.
pub(crate) fn install(
    scheduler: &Scheduler,
    device: &Arc<GpuDevice>,
    clocks: &Arc<Clocks>,
    (module, graph): (ModuleName, &'static str),
) -> Result<GraphSlot, String> {
    let encode = TimedEncode {
        inner: NativeEncodeTask::new(device),
        clocks: Arc::clone(clocks),
    };
    let submit: Box<dyn ExclusiveTask> = Box::new(TimedSubmit {
        inner: SubmitTask::new(device),
        clocks: Arc::clone(clocks),
    });
    let nodes = vec![
        NodeSpec::new("encode", module, NodeKind::Parallel(Box::new(encode))),
        NodeSpec::new("submit", module, NodeKind::Exclusive(submit)),
    ];
    let compiled = scheduler
        .compile_graph(GraphSpec::new(graph, nodes))
        .map_err(|e| format!("the graph of an image: {e}"))?;
    let bound = compiled
        .bind(&mut ())
        .map_err(|refused| format!("the graph of an image, node {}", refused.node))?;
    let slot = scheduler
        .reserve_graph_slot()
        .map_err(|e| format!("a slot of graph: {e}"))?;
    scheduler
        .install_graph(slot, bound)
        .map_err(|refused| format!("installing the graph of an image: {}", refused.error))?;
    Ok(slot)
}

/// The options of a device of `parts` parts: the declared defaults of the crate built, but the
/// cases of image made at its opening, one per part at least (`gpu.pools.image_cases`, whose rule
/// in the module is the workers that encode), and the reserves a queue holds raised, when the
/// default is under it, to the floor those cases ask by the crate's own check
/// (`DeviceOptions::image_case_bound`, `gpu.pools.max_per_queue`). No service point of the module
/// makes the cases a growth of the workers asks, and the plan never shares an image in more parts
/// than cases were taken.
pub fn options_for(parts: u32) -> Result<DeviceOptions, String> {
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
        Err(e) => return Err(format!("the options of the device: {e}")),
    }
    options
        .image_case_bound()
        .map_err(|e| format!("the options of the device: {e}"))?;
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(config.frame_workers, Count::Set(parts));
        assert_eq!(config.service_workers, Count::Set(NO_SERVICE_WORKER));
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
