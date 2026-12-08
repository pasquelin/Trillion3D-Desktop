//! The images the bench plays (README.md of the bench, « Ce que le banc mesure »): a device of the
//! reference backend, a scheduler of the machine read on it, and the graph of an image — the node
//! that encodes by blocks (`NativeEncodeTask`), then the node that submits (`SubmitTask`) — run
//! from the thread of the program, image after image, each submitted and waited for: the round
//! of every image is taken whole by its submission, the case the plan of the next one starts from
//! (docs/design/gpu.md, amendment 34, line 7).
//!
//! The two nodes are the crate's own, wrapped: the plan of the node that encodes
//! (`FrameTask::plan`, the plan of the image, `ImageWork::plan`), each call of its parts
//! (`FrameTask::run`) and the node that submits (`ExclusiveTask::run`, `submit_image`, whose
//! taking of the cases of the round line 7 changes) are timed, an instant before and one after,
//! nothing between them but the crate's call. Nothing else of the image is timed: neither the
//! recording of its tapes, nor the claim of its cases, nor the wait for its value.
//!
//! Two shapes, each a device and a scheduler of its own:
//!
//! - `plain`: every band of the image a tape recorded for it (one fill of one word each), the
//!   path of line 7 alone;
//! - `kept`: every band a kept tape, the same from one image to the next, each with its part of
//!   the kept table; the plan reads whether its form is chosen (`ImageTape::resubmitted`) three
//!   times per band, the parts once more (line 8). No form is ever made: forms are made at the
//!   service point of the module alone (`serve_kept_forms`, inside the crate), which no public
//!   call reaches; each read of line 8 is the same instructions whether the form is chosen or
//!   not, but a band whose form is chosen is not read again by the parts: the kept paths read an
//!   upper bound of the gain of line 8 per band (README.md, « Ce que le banc ne mesure pas »).
//!
//! The submission on the reference backend runs every command of the image on the processor: the
//! paths `*-submit` hold that execution, and cannot show the cost of the flag line 7 sets there.
//!
//! A lot is R images; its value is the time of their plans (or of their parts, or of their
//! submissions), summed, divided by R: ns per image. A lot whose image did not run as asked (a
//! plan or a submission that did not run once, a plan of another count of blocks than the parts
//! asked, a claim refused for want of a free case, a value not submitted or not reached) is
//! refused, and the shape stops on it.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use t3dd_alloc::declare_account;
use t3dd_base::{ModuleName, NanoDuration};
use t3dd_collections::intern;
use t3dd_gpu::reference::{ALL_LINKS, ReferenceBackend, simulated_adapter, simulated_profile};
use t3dd_gpu::{
    AdapterId, AdapterKind, ApiFamily, BufferDesc, BufferId, BufferRange, BufferRef, BufferUsage,
    DeviceOptions, FloorVerdict, GpuDevice, GpuError, GpuPoolSettings, GpuSystem, ImageTape,
    ImageTapes, KeptTape, MemoryKind, NativeEncodeTask, PassHeader, PassRegion, QueueRole,
    SubmitTask, TimelinePoint,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, Count, ExclusiveOutcome,
    ExclusiveTask, FrameTask, GraphSlot, GraphSpec, NodeKind, NodeSpec, PlanInput, RunInput,
    RunOutcome, RunWait, Scheduler, SchedulerConfig, TaskContext, TaskFault, ThrottleConfig,
    VersionBase, WorkPlan,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

/// The module the nodes of the bench belong to.
const MODULE: ModuleName = ModuleName("bench.gpu_plan");
/// The account of the buffer the tapes fill.
const ACCOUNT: &str = "bench.gpu_plan";
/// The name of the graph of an image.
const GRAPH: &str = "bench.gpu_plan.image";
/// The role of the thread of the program, attached to the scheduler.
const ATTACHED: &str = "bench.gpu_plan";

/// Fixed (structure): the one adapter the reference backend lists, opened by every shape.
const ADAPTER: AdapterId = AdapterId(1);
/// Fixed (structure): the bytes of the word each band fills.
const WORD_BYTES: u64 = 4;
/// Fixed (structure): the first number of pass: a pass is numbered from 1, one per band.
const FIRST_PASS: u32 = 1;
/// Fixed (structure): one plan and one submission per image: the graph runs each node once; one
/// reading of the clock for the value of a plan or of a submission.
const ONE_PLAN: u64 = 1;
/// Fixed (structure): the thread of the program, attached while the workers of frame run; a
/// shape refuses more busy threads than the units of the machine.
const ATTACHED_THREADS: u64 = 1;
/// Fixed (structure): no worker of service: the graph of an image runs on the workers of frame,
/// and nothing of the module serves between two images.
const NO_SERVICE_WORKER: u32 = 0;

/// A shape of the image (README.md of the bench).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// Every band a tape recorded for this image.
    Plain,
    /// Every band a kept tape, the same from one image to the next.
    Kept,
}

impl Shape {
    /// Fixed (structure): every shape, in the order a launch plays them.
    pub const ALL: [Shape; 2] = [Shape::Plain, Shape::Kept];

    /// Its name, as the settings and the result write it.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Plain => "plain",
            Shape::Kept => "kept",
        }
    }

    fn named(name: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// The settings of a launch, read from `--params`.
#[derive(Clone, Debug)]
struct Setup {
    shapes: Vec<Shape>,
    bands: u32,
    parts: u32,
    images: u64,
    lots: u64,
    warmup_lots: u64,
    wait_limit: NanoDuration,
    clock_step_changes: u64,
}

/// The whole number `key` of `params`, within 32 bits.
fn narrow(params: &ParamsReader, key: &str) -> Result<u32, String> {
    u32::try_from(params.whole(key)?).map_err(|_| format!("--params: '{key}' is past 32 bits"))
}

impl Setup {
    fn read(params: &ParamsReader) -> Result<Setup, String> {
        let mut shapes = Vec::new();
        for name in params.texts("shapes")? {
            shapes.push(Shape::named(&name).ok_or_else(|| format!("unknown shape '{name}'"))?);
        }
        let setup = Setup {
            // In the order of `Shape::ALL`, each once.
            shapes: Shape::ALL
                .into_iter()
                .filter(|s| shapes.contains(s))
                .collect(),
            bands: narrow(params, "bands")?,
            parts: narrow(params, "parts")?,
            images: params.whole("images")?,
            lots: params.whole("lots")?,
            warmup_lots: params.whole("warmup_lots")?,
            wait_limit: NanoDuration(params.whole("wait_limit_ms")?.saturating_mul(NS_PER_MS)),
            clock_step_changes: params.whole("clock_step_changes")?,
        };
        if setup.shapes.is_empty() || setup.bands == 0 || setup.parts == 0 || setup.images == 0 {
            return Err("--params: a shape, a band, a part and an image at least".to_owned());
        }
        if !setup.bands.is_multiple_of(setup.parts) {
            return Err(format!(
                "--params: the parts ({}) must divide the bands ({}): the plan shares equal bands \
                 in as many blocks as parts only then",
                setup.parts, setup.bands
            ));
        }
        Ok(setup)
    }
}

/// Fixed (math): the nanoseconds of a millisecond.
const NS_PER_MS: u64 = 1_000_000;

/// What the wrapped node read of one image: written by the thread that plans and by the
/// participants that run the parts, read by the thread of the program once the image ended.
#[derive(Default)]
struct Clocks {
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
struct Reading {
    plan_ns: u64,
    plans: u64,
    blocks: u64,
    participants: u64,
    parts_ns: u64,
    part_calls: u64,
    submit_ns: u64,
    submits: u64,
}

impl Clocks {
    /// What the image that just ended wrote, every counter set back to zero for the next.
    /// Acquire: the image's writes (release) before its end, which the wait of the run orders too.
    fn take(&self) -> Reading {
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

/// The crate's node that encodes, its plan and each call of its parts timed.
struct TimedEncode {
    inner: NativeEncodeTask,
    clocks: Arc<Clocks>,
}

/// The nanoseconds of `took`, saturated.
fn nanos(took: Duration) -> u64 {
    u64::try_from(took.as_nanos()).unwrap_or(u64::MAX)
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
fn machine() -> Result<CpuTopology, String> {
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
fn config(parts: u32) -> SchedulerConfig {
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

/// A lot refused: the image that did not run as asked, and why. The first image of a device,
/// played before any lot, has no lot (`None`, written `null`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Refused {
    lot: Option<u64>,
    image: u64,
    why: String,
}

/// Why `reading` is not an image of the shape as asked: `expected` blocks, one plan and one
/// submission.
fn not_as_asked(reading: &Reading, expected: u64) -> Option<String> {
    if reading.plans != ONE_PLAN {
        return Some(format!("{} plans, not one", reading.plans));
    }
    if reading.submits != ONE_PLAN {
        return Some(format!("{} submissions, not one", reading.submits));
    }
    if reading.blocks != expected {
        return Some(format!(
            "a plan of {} blocks, not {expected}: the image was refused, or shared in other parts \
             than asked",
            reading.blocks
        ));
    }
    None
}

/// The lots of a shape: their values, and the lot refused, when one was.
#[derive(Default)]
struct Lots {
    /// The values of the lots kept, of the plans.
    plan: Vec<f64>,
    /// The values of the lots kept, of the parts.
    parts: Vec<f64>,
    /// The values of the lots kept, of the submissions.
    submit: Vec<f64>,
    /// The most calls of the parts in one image of a lot kept: the readings a value of `parts`
    /// sums, per image.
    most_part_calls: u64,
    /// The participants the last plan saw.
    participants: u64,
    refused: Option<Refused>,
}

/// One shape played: its device, its scheduler, its images.
struct Played {
    shape: Shape,
    lots: Lots,
    table: Value,
    scheduler_config: String,
}

/// What a shape holds while it plays.
struct Stage {
    shape: Shape,
    device: Arc<GpuDevice>,
    clocks: Arc<Clocks>,
    me: AttachedThread,
    slot: GraphSlot,
    target: BufferId,
    lists: Option<ImageTapes>,
    kept: Vec<KeptTape>,
    region: u32,
    submitted: u64,
    bands: u32,
    wait_limit: NanoDuration,
}

/// The tape of the band `band`: one pass of copy on the main queue that fills its word.
fn band_tape(
    device: &GpuDevice,
    target: BufferId,
    band: u32,
) -> Result<t3dd_gpu::CommandTape, String> {
    let header = PassHeader::main(FIRST_PASS.saturating_add(band), PassRegion::without());
    let mut pass = device
        .begin_copy(&header)
        .map_err(|e| format!("a pass: {e}"))?;
    pass.fill_buffer(
        BufferRange {
            buffer: BufferRef::Buffer(target),
            offset: u64::from(band) * WORD_BYTES,
            bytes: WORD_BYTES,
        },
        band,
    );
    pass.finish().map_err(|e| format!("a tape: {e}"))
}

impl Stage {
    /// One image: its cases claimed, its tapes lent, its graph run to its end, its tapes taken
    /// back, its value waited for; then what the wrapped node read of it. The image did not run
    /// as asked (the inner error, which refuses its lot) when its cases were refused for want of
    /// a free one (`gpu.pool_exhausted`), when it submitted no value of its own, or when its value
    /// was not reached; any other failure stops the launch (the outer error). The cases are
    /// claimed before the list is filled: a refusal leaves the kept tapes where they were.
    fn image(&mut self) -> Result<Result<Reading, String>, String> {
        match self.device.claim_image_cases(self.region) {
            Ok(()) => {}
            Err(e @ GpuError::PoolExhausted { .. }) => {
                return Ok(Err(format!("the cases of the image were refused: {e}")));
            }
            Err(e) => return Err(format!("the cases of the image: {e}")),
        }
        self.region = (self.region + 1) % self.device.upload_ring().regions().max(1);
        let mut tapes = self.lists.take().ok_or("the list of the tapes was lost")?;
        match self.shape {
            Shape::Plain => {
                for band in 0..self.bands {
                    let tape = band_tape(&self.device, self.target, band)?;
                    tapes
                        .push(ImageTape::Recorded(tape))
                        .map_err(|_| "the list of the tapes is full".to_owned())?;
                }
            }
            Shape::Kept => {
                for kept in self.kept.drain(..) {
                    tapes
                        .push(ImageTape::Kept(kept))
                        .map_err(|_| "the list of the tapes is full".to_owned())?;
                }
            }
        }
        self.device
            .lend_image_tapes(tapes)
            .map_err(|_| "the tapes were not lent".to_owned())?;
        run_once(&mut self.me, self.slot)?;
        let mut tapes = self
            .device
            .take_back_image_tapes()
            .ok_or("the tapes were not given back")?;
        for tape in tapes.drain() {
            match tape {
                ImageTape::Kept(kept) => self.kept.push(kept),
                ImageTape::Recorded(recorded) => drop(recorded),
            }
        }
        self.lists = Some(tapes);
        let submitted = self
            .device
            .queue_report()
            .iter()
            .find(|entry| entry.role == QueueRole::Main)
            .map_or(0, |entry| entry.submitted);
        if submitted <= self.submitted {
            return Ok(Err(format!(
                "the image submitted no value of its own ({submitted} after {})",
                self.submitted
            )));
        }
        self.submitted = submitted;
        let point = TimelinePoint {
            role: QueueRole::Main,
            value: submitted,
        };
        if let Err(e) = self.device.wait_until(point, self.wait_limit) {
            return Ok(Err(format!(
                "the value {submitted} of the image was not reached: {e}"
            )));
        }
        Ok(Ok(self.clocks.take()))
    }
}

/// Runs the graph of `slot` once, in the band of a frame, to its end: a run that does not end
/// done stops the shape.
fn run_once(me: &mut AttachedThread, slot: GraphSlot) -> Result<(), String> {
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

/// Compiles, binds and installs the graph of an image of `device`, its node that encodes
/// wrapped by `clocks`.
fn install(
    scheduler: &Scheduler,
    device: &Arc<GpuDevice>,
    clocks: &Arc<Clocks>,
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
        NodeSpec::new("encode", MODULE, NodeKind::Parallel(Box::new(encode))),
        NodeSpec::new("submit", MODULE, NodeKind::Exclusive(submit)),
    ];
    let compiled = scheduler
        .compile_graph(GraphSpec::new(GRAPH, nodes))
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

/// The options of the device of a shape: the declared defaults of the crate built, but the cases
/// of image made at its opening, one per part at least (`gpu.pools.image_cases`, whose rule in
/// the module is the workers that encode), and the reserves a queue holds raised, when the
/// default is under it, to the floor those cases ask by the crate's own check
/// (`DeviceOptions::image_case_bound`, `gpu.pools.max_per_queue`). No service point runs here to
/// make the cases a growth of the workers asks, and the plan never shares an image in more parts
/// than cases were taken.
fn options_for(parts: u32) -> Result<DeviceOptions, String> {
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

/// Refuses more bands than an image holds (`gpu.tape.tapes_per_image`), and, for the shape
/// `kept`, than the kept table has parts (`gpu.kept.max_tapes`): past it, a band is kept without
/// a part, and its reads of line 8 are not those the bench measures.
fn room_for_the_bands(shape: Shape, bands: u32, options: &DeviceOptions) -> Result<(), String> {
    let (per_image, kept) = (
        options.tapes.tape.tapes_per_image,
        options.tapes.kept.max_tapes,
    );
    if bands > per_image {
        return Err(format!(
            "{bands} bands, past the {per_image} tapes of an image (gpu.tape.tapes_per_image)"
        ));
    }
    if shape == Shape::Kept && bands > kept {
        return Err(format!(
            "{bands} bands kept, past the {kept} parts of the kept table (gpu.kept.max_tapes): a \
             band without its part reads no form"
        ));
    }
    Ok(())
}

/// Plays `shape` with `setup` on `topology`.
fn play(shape: Shape, setup: &Setup, topology: &CpuTopology) -> Result<Played, String> {
    let units = u64::from(topology.permitted_units().len());
    let busy = u64::from(setup.parts).saturating_add(ATTACHED_THREADS);
    if busy > units {
        return Err(format!(
            "{}: {busy} busy threads on a machine of {units} units; lower the parts",
            shape.name()
        ));
    }
    let adapter = simulated_adapter(
        ADAPTER,
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        simulated_profile(ApiFamily::Vulkan, ALL_LINKS),
    )
    .map_err(|e| format!("the adapter of the reference: {e:?}"))?;
    let mut system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![adapter])), None)
        .map_err(|e| format!("the reference backend: {e}"))?;
    let options = options_for(setup.parts)?;
    room_for_the_bands(shape, setup.bands, &options)?;
    let device = Arc::new(
        system
            .open(ADAPTER, &options)
            .map_err(|e| format!("the device: {e}"))?,
    );
    let account = declare_account(ACCOUNT).map_err(|_| "an account".to_owned())?;
    let target = device
        .create_buffer(
            &BufferDesc {
                bytes: u64::from(setup.bands) * WORD_BYTES,
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
                account,
                name: intern(ACCOUNT).map_err(|e| format!("a name: {e:?}"))?,
            },
            None,
        )
        .map_err(|e| format!("the buffer of the bands: {e}"))?;
    let mut kept = Vec::new();
    if shape == Shape::Kept {
        for band in 0..setup.bands {
            let tape = band_tape(&device, target, band)?;
            kept.push(tape.keep().map_err(|e| format!("a kept tape: {e}"))?);
        }
    }
    let scheduler_config = config(setup.parts);
    let scheduler = Scheduler::start(&scheduler_config, topology)
        .map_err(|e| format!("the scheduler of {}: {e}", shape.name()))?;
    let counts = scheduler.worker_counts();
    if counts.frame != setup.parts || counts.service != NO_SERVICE_WORKER {
        let why = format!(
            "{}: the scheduler runs {} workers of frame and {} of service, not {} and 0",
            shape.name(),
            counts.frame,
            counts.service,
            setup.parts
        );
        scheduler.stop();
        return Err(why);
    }
    let me = scheduler
        .attach_current_thread(AttachedRole::Participant(ATTACHED), CoreOccupancy::Sleeping)
        .map_err(|e| format!("the thread of the program: {e}"))?;
    let clocks = Arc::new(Clocks::default());
    let slot = install(&scheduler, &device, &clocks)?;
    let mut stage = Stage {
        shape,
        device: Arc::clone(&device),
        clocks,
        me,
        slot,
        target,
        lists: Some(device.new_image_tapes()),
        kept,
        region: 0,
        submitted: 0,
        bands: setup.bands,
        wait_limit: setup.wait_limit,
    };
    let played = lots(&mut stage, setup);
    let defaults = DeviceOptions::default();
    let table = json!({
        "bands": setup.bands,
        "parts_asked": setup.parts,
        "images_per_lot": setup.images,
        "image_cases_default": defaults.tapes.pools.image_cases,
        "image_cases_opened": options.tapes.pools.image_cases,
        "max_per_queue_default": defaults.tapes.pools.max_per_queue,
        "max_per_queue_opened": options.tapes.pools.max_per_queue,
        "kept_max_tapes": options.tapes.kept.max_tapes,
        "tapes_per_image": options.tapes.tape.tapes_per_image,
        "min_block_words": options.tapes.encode.min_block_words,
        "kept_tapes_held": stage.kept.len(),
        "adapter": "the simulated adapter of the reference backend, column Vulkan, every link",
    });
    // Dropped in order: the tapes, the thread attached and the graph, the scheduler, the device,
    // the system.
    drop(stage);
    scheduler.stop();
    drop(device);
    drop(system);
    Ok(Played {
        shape,
        lots: played?,
        table,
        scheduler_config: format!("{scheduler_config:?}"),
    })
}

/// Plays the lots of `setup` on `stage`: the warm-up, then the lots kept. The blocks expected of
/// every plan are the parts asked: the parts divide the bands (`Setup::read`) and the floor of a
/// block is 0, so the plan shares the bands of the main queue in as many blocks as parts.
fn lots(stage: &mut Stage, setup: &Setup) -> Result<Lots, String> {
    let mut out = Lots::default();
    let expected = u64::from(setup.parts);
    let all = setup.warmup_lots.saturating_add(setup.lots);
    // The first image of a device plans for the parts the one before wanted: none; its cases
    // are taken for one part, and the next image for all. Played before the first lot.
    if let Err(why) = stage.image()? {
        out.refused = Some(Refused {
            lot: None,
            image: 0,
            why: format!("the first image of the device: {why}"),
        });
        return Ok(out);
    }
    for lot in 0..all {
        let (mut plan_ns, mut parts_ns, mut submit_ns, mut calls) = (0_u64, 0_u64, 0_u64, 0_u64);
        for image in 0..setup.images {
            let reading = match stage.image()? {
                Ok(reading) => reading,
                Err(why) => {
                    out.refused = Some(Refused {
                        lot: Some(lot),
                        image,
                        why,
                    });
                    return Ok(out);
                }
            };
            if let Some(why) = not_as_asked(&reading, expected) {
                out.refused = Some(Refused {
                    lot: Some(lot),
                    image,
                    why,
                });
                return Ok(out);
            }
            plan_ns = plan_ns.saturating_add(reading.plan_ns);
            parts_ns = parts_ns.saturating_add(reading.parts_ns);
            submit_ns = submit_ns.saturating_add(reading.submit_ns);
            calls = calls.max(reading.part_calls);
            out.participants = reading.participants;
        }
        if lot >= setup.warmup_lots {
            out.plan.push(plan_ns as f64 / setup.images as f64);
            out.parts.push(parts_ns as f64 / setup.images as f64);
            out.submit.push(submit_ns as f64 / setup.images as f64);
            out.most_part_calls = out.most_part_calls.max(calls);
        }
    }
    Ok(out)
}

impl Played {
    /// The three paths of the shape as the command reads them: `<shape>-plan`, `<shape>-parts` and
    /// `<shape>-submit`. `readings_per_unit` is the readings of the clock one image's value sums:
    /// one for a plan or a submission, the calls of the parts for the parts; `null` when no lot
    /// was kept, none having been read.
    /// A lot holds `images` images.
    fn written(&self, images: u64) -> Vec<Value> {
        let lots = &self.lots;
        let refused = lots
            .refused
            .as_ref()
            .map(|r| json!({ "lot": r.lot, "image": r.image, "why": r.why }));
        let path = |stage: &str, values: &[f64], readings: u64| {
            let readings = if values.is_empty() {
                Value::Null
            } else {
                json!(readings)
            };
            json!({
                "path": format!("{}-{stage}", self.shape.name()),
                "units_per_lot": images,
                "values": values,
                "readings_per_unit": readings,
                "participants_seen": lots.participants,
                "refused": refused,
                "table": self.table,
                "scheduler_config": self.scheduler_config,
            })
        };
        vec![
            path("plan", &lots.plan, ONE_PLAN),
            path("parts", &lots.parts, lots.most_part_calls),
            path("submit", &lots.submit, ONE_PLAN),
        ]
    }
}

/// Plays every shape `params` names and prints their paths, with the step of the clock read once,
/// outside any lot: each path's resolution (`resolution_ns`), the finest one reading of its time
/// is read to.
pub fn run(params: &ParamsReader) -> Result<Value, String> {
    let setup = Setup::read(params)?;
    let topology = machine()?;
    let mut paths = Vec::new();
    for &shape in &setup.shapes {
        let played = play(shape, &setup, &topology)?;
        paths.extend(played.written(setup.images));
    }
    let step = bench_runner::clock_step_ns(setup.clock_step_changes)
        .ok_or("the step of the clock was not read: no change asked")?;
    for path in &mut paths {
        path["resolution_ns"] = json!(step);
    }
    Ok(json!({ "paths": paths, "clock_step_ns": step }))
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
    }

    #[test]
    fn the_bands_fit_the_image_and_the_kept_table() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.tapes_per_image = 64;
        options.tapes.kept.max_tapes = 32;
        assert!(room_for_the_bands(Shape::Plain, 64, &options).is_ok());
        assert!(room_for_the_bands(Shape::Plain, 65, &options).is_err());
        assert!(room_for_the_bands(Shape::Kept, 32, &options).is_ok());
        assert!(room_for_the_bands(Shape::Kept, 33, &options).is_err());
    }

    #[test]
    fn the_shapes_are_read_by_their_names() {
        for shape in Shape::ALL {
            assert_eq!(Shape::named(shape.name()), Some(shape));
        }
        assert_eq!(Shape::named("tir"), None);
    }

    #[test]
    fn the_settings_need_a_shape_a_band_a_part_and_an_image() {
        let params = json!({
            "shapes": ["kept", "plain"], "bands": 64, "parts": 8, "images": 16, "lots": 1,
            "warmup_lots": 0, "wait_limit_ms": 1, "clock_step_changes": 1,
        });
        let setup = Setup::read(&ParamsReader(&params)).unwrap_or_else(|e| panic!("{e}"));
        // In the order of `Shape::ALL`.
        assert_eq!(setup.shapes, vec![Shape::Plain, Shape::Kept]);
        let mut none = params.clone();
        none["parts"] = json!(0);
        assert!(Setup::read(&ParamsReader(&none)).is_err());
        let mut uneven = params.clone();
        uneven["parts"] = json!(7);
        assert!(Setup::read(&ParamsReader(&uneven)).is_err());
        let mut unknown = params;
        unknown["shapes"] = json!(["tir"]);
        assert!(Setup::read(&ParamsReader(&unknown)).is_err());
    }
}
