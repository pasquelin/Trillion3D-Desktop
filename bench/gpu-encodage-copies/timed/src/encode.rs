//! The encoding shapes (README.md of the bench, « Ce que le banc mesure »): a device of Metal, a
//! scheduler of the machine read on it, and the graph of an image — the node that encodes by
//! blocks (`NativeEncodeTask`), then the node that submits (`SubmitTask`) — run from the thread of
//! the program, image after image, each submitted and waited for, a service point played between
//! two images as a game's module plays one.
//!
//! Every band of an image is a pass of copies of N commands, recorded for that image:
//!
//! - `buffer`: N copies of `copy_bytes` from a source buffer into the band's own range of a
//!   destination buffer (`PassRecorder::copy_buffer`);
//! - `rows`: N copies of one row of `row_texels` texels from a source buffer into the band's own
//!   rows of a texture (`PassRecorder::copy_texture`, `TextureCopy::BufferToTexture`).
//!
//! Each command names two resources, which the realization finds by its tables when it encodes
//! the pass (docs/design/gpu.md amendment 34, line 1). Only the calls of the parts of the node that
//! encodes are timed (`FrameTask::run`, the encoding of the bands into the native batch), an
//! instant before and one after, nothing between them but the crate's call: neither the plan, nor
//! the recording of the bands, nor the submission, nor the wait for the value.
//!
//! A lot is R images; its value is the time of their parts, summed, divided by R: ns per image;
//! the result gives it per command beside. A lot whose image did not run as asked (a plan or a
//! submission that did not run once, a plan of another count of blocks than the parts asked, a
//! claim refused for want of a free case, a value not submitted or not reached) is refused, and
//! the shape stops on it. After the last lot, the destination is read back: every copy must have
//! arrived, the source's word at every place written; otherwise commands were skipped at their
//! encoding, and the launch stops, measuring nothing.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use t3dd_base::NanoDuration;
use t3dd_gpu::{
    BufferCopy, BufferId, BufferRange, BufferRef, BufferTexels, CommandTape, DeviceOptions,
    GpuDevice, GpuError, ImageTape, ImageTapes, Layout, NativeEncodeTask, PassHeader, PassRegion,
    ReadSource, SubmitTask, SubresourceRange, SyncCut, TextureCopy, TextureFormat, TextureId,
    TextureRegion,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, Count, ExclusiveTask, FrameTask,
    GraphSlot, GraphSpec, NodeKind, NodeSpec, PlanInput, RunOutcome, RunWait, Scheduler,
    SchedulerConfig, TaskContext, TaskFault, ThrottleConfig, VersionBase, WorkPlan,
};
use t3dd_topology::CpuTopology;

use crate::device::{self, Maker};
use crate::setup::{Setup, Shape};

/// The module the nodes of the bench belong to.
const MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("bench.gpu_copies");
/// The name of the graph of an image.
const GRAPH: &str = "bench.gpu_copies.image";
/// The role of the thread of the program, attached to the scheduler.
const ATTACHED: &str = "bench.gpu_copies";
/// Fixed (format): the format of the texture of the rows, four bytes a texel.
const ROWS_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
/// Fixed (format): the word the source holds, its four bytes alike, since Metal fills by a byte
/// (a word whose bytes differ is a path blocked there): a copy that did not arrive leaves the
/// cleared word, or what the card held.
const SOURCE_WORD: u32 = 0xA5A5_A5A5;
/// Fixed (format): the word the destination buffer is cleared to before the first image.
const CLEARED_WORD: u32 = 0;
/// Fixed (format): the bytes of a word.
const WORD_BYTES: u64 = 4;
/// Fixed (structure): the first number of pass: a pass is numbered from 1, one per band.
const FIRST_PASS: u32 = 1;
/// Fixed (structure): one plan and one submission per image: the graph runs each node once.
const ONE: u64 = 1;
/// Fixed (structure): the thread of the program, attached while the workers of frame run.
const ATTACHED_THREADS: u64 = 1;
/// Fixed (structure): no worker of service: the graph of an image runs on the workers of frame.
const NO_SERVICE_WORKER: u32 = 0;
/// Fixed (structure): the one case of the ring of the check.
const ONE_CASE: u32 = 1;
/// Fixed (structure): the first level and layer, the only ones of the texture of the rows.
const FIRST_LEVEL: SubresourceRange = SubresourceRange {
    first_mip: 0,
    mips: 1,
    first_layer: 0,
    layers: 1,
};

/// What the wrapped node read of one image: written by the thread that plans and by the
/// participants that run the parts, read by the thread of the program once the image ended.
#[derive(Default)]
struct Clocks {
    plans: AtomicU64,
    blocks: AtomicU64,
    parts_ns: AtomicU64,
    part_calls: AtomicU64,
}

/// What one image gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reading {
    plans: u64,
    blocks: u64,
    parts_ns: u64,
    part_calls: u64,
}

impl Clocks {
    /// What the image that just ended wrote, every counter set back to zero for the next.
    /// Acquire: the image's writes (release) before its end, which the wait of the run orders too.
    fn take(&self) -> Reading {
        Reading {
            plans: self.plans.swap(0, Ordering::Acquire),
            blocks: self.blocks.swap(0, Ordering::Acquire),
            parts_ns: self.parts_ns.swap(0, Ordering::Acquire),
            part_calls: self.part_calls.swap(0, Ordering::Acquire),
        }
    }
}

/// The nanoseconds of `took`, saturated.
fn nanos(took: Duration) -> u64 {
    u64::try_from(took.as_nanos()).unwrap_or(u64::MAX)
}

/// The crate's node that encodes, each call of its parts timed; its plan counted, not timed.
struct TimedEncode {
    inner: NativeEncodeTask,
    clocks: Arc<Clocks>,
}

impl FrameTask for TimedEncode {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        let plan = self.inner.plan(input);
        // Release: read by the thread of the program after the end of the image.
        self.clocks.plans.fetch_add(1, Ordering::Release);
        self.clocks
            .blocks
            .store(u64::from(plan.blocks), Ordering::Release);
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
    let submit: Box<dyn ExclusiveTask> = Box::new(SubmitTask::new(device));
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

/// The objects of a shape: the source, the destination, and the place and the step of each copy.
#[derive(Clone, Copy)]
struct Objects {
    source: BufferId,
    /// The destination: a buffer for `buffer`, a texture for `rows`.
    destination: Destination,
    /// The bytes a copy reads from the source, and the step between two places of the source.
    copy: u64,
    step: u64,
}

#[derive(Clone, Copy)]
enum Destination {
    Buffer(BufferId),
    Rows(TextureId),
}

/// The least common multiple of two steps, each one at least.
fn least_common_multiple(a: u64, b: u64) -> u64 {
    let (a, b) = (a.max(1), b.max(1));
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

/// The step between two rows of the source of `rows` and the step of the rows of its reading
/// back: a row of `row_texels` texels, raised to the steps the device asks of the start and the
/// step of the rows of a copy into a texture, and to those of a reading of a texture into a case
/// of a ring (the step of the slices of its upload ring and that of the rows of a copy).
fn row_steps(device: &GpuDevice, row_texels: u32) -> (u64, u64) {
    let limits = &device.capabilities().profile().limits;
    let row = u64::from(row_texels) * ROWS_FORMAT.texel_bytes();
    let pitch = u64::from(limits.copy_row_pitch_align_bytes);
    let source = least_common_multiple(pitch, u64::from(limits.buffer_to_texture_align_bytes));
    let read = least_common_multiple(pitch, u64::from(limits.upload_align_bytes));
    (row.next_multiple_of(source), row.next_multiple_of(read))
}

/// The tape of the band `band` of `shape`: one pass of copies on the main queue, N commands, each
/// into the band's own places.
fn band_tape(
    device: &GpuDevice,
    objects: &Objects,
    setup: &Setup,
    band: u32,
) -> Result<CommandTape, String> {
    let header = PassHeader::main(FIRST_PASS.saturating_add(band), PassRegion::without());
    let mut pass = device
        .begin_copy(&header)
        .map_err(|e| format!("a pass: {e}"))?;
    let first = u64::from(band) * u64::from(setup.copies);
    for copy in 0..setup.copies {
        let from = BufferRange {
            buffer: BufferRef::Buffer(objects.source),
            offset: u64::from(copy) * objects.step,
            bytes: objects.copy,
        };
        let place = first + u64::from(copy);
        match objects.destination {
            Destination::Buffer(to) => pass.copy_buffer(&BufferCopy {
                from,
                to,
                to_offset: place * objects.copy,
            }),
            Destination::Rows(texture) => pass.copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels {
                    range: from,
                    row_bytes: u32::try_from(objects.step)
                        .map_err(|_| "a row past 32 bits".to_owned())?,
                },
                to: TextureRegion {
                    texture,
                    mip: 0,
                    layer: 0,
                    x: 0,
                    y: u32::try_from(place).map_err(|_| "a row past 32 bits".to_owned())?,
                },
                extent: [setup.row_texels, 1],
            }),
        }
    }
    pass.finish().map_err(|e| format!("a tape: {e}"))
}

/// What a shape holds while it plays.
struct Stage<'s> {
    device: Arc<GpuDevice>,
    clocks: Arc<Clocks>,
    me: AttachedThread,
    slot: GraphSlot,
    objects: Objects,
    lists: Option<ImageTapes>,
    region: u32,
    submitted: u64,
    setup: &'s Setup,
    wait_limit: NanoDuration,
}

impl Stage<'_> {
    /// One image: its cases claimed, its bands recorded and lent, its graph run to its end, its
    /// tapes taken back, its value waited for, a service point played; then what the wrapped node
    /// read of it. The image did not run as asked (the inner error, which refuses its lot) when
    /// its cases were refused for want of a free one (`gpu.pool_exhausted`), when it submitted no
    /// value of its own, or when its value was not reached; any other failure stops the launch
    /// (the outer error).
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
        for band in 0..self.setup.bands {
            let tape = band_tape(&self.device, &self.objects, self.setup, band)?;
            tapes
                .push(ImageTape::Recorded(tape))
                .map_err(|_| "the list of the tapes is full".to_owned())?;
        }
        self.device
            .lend_image_tapes(tapes)
            .map_err(|_| "the tapes were not lent".to_owned())?;
        run_once(&mut self.me, self.slot)?;
        let mut tapes = self
            .device
            .take_back_image_tapes()
            .ok_or("the tapes were not given back")?;
        tapes.drain().for_each(drop);
        self.lists = Some(tapes);
        let point = device::last_submitted(&self.device);
        if point.value <= self.submitted {
            return Ok(Err(format!(
                "the image submitted no value of its own ({} after {})",
                point.value, self.submitted
            )));
        }
        self.submitted = point.value;
        if let Err(e) = self.device.wait_until(point, self.wait_limit) {
            return Ok(Err(format!(
                "the value {} of the image was not reached: {e}",
                point.value
            )));
        }
        device::serve(&self.device)?;
        Ok(Ok(self.clocks.take()))
    }
}

/// Why `reading` is not an image of the shape as asked: `expected` blocks, one plan, and at least
/// one call of the parts.
fn not_as_asked(reading: &Reading, expected: u64) -> Option<String> {
    if reading.plans != ONE {
        return Some(format!("{} plans, not one", reading.plans));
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

/// A lot refused: the image that did not run as asked, and why. The first image of a device,
/// played before any lot, has no lot (`None`, written `null`).
struct Refused {
    lot: Option<u64>,
    image: u64,
    why: String,
}

/// The lots of a shape: their values, and the lot refused, when one was.
#[derive(Default)]
struct Lots {
    /// The values of the lots kept, in ns per image.
    values: Vec<f64>,
    /// The most calls of the parts in one image of a lot kept: the readings a value sums.
    most_part_calls: u64,
    refused: Option<Refused>,
}

/// Plays the lots of `setup` on `stage`: the first image of the device, the warm-up, then the
/// lots kept. The blocks expected of every plan are the parts asked: the parts divide the bands.
fn lots(stage: &mut Stage<'_>, setup: &Setup) -> Result<Lots, String> {
    let mut out = Lots::default();
    let expected = u64::from(setup.parts);
    // The first image of a device plans for the parts the one before wanted: none; played before
    // the first lot.
    if let Err(why) = stage.image()? {
        out.refused = Some(Refused {
            lot: None,
            image: 0,
            why: format!("the first image of the device: {why}"),
        });
        return Ok(out);
    }
    let all = setup.warmup_lots.saturating_add(setup.lots);
    for lot in 0..all {
        let (mut parts_ns, mut calls) = (0_u64, 0_u64);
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
            parts_ns = parts_ns.saturating_add(reading.parts_ns);
            calls = calls.max(reading.part_calls);
        }
        if lot >= setup.warmup_lots {
            out.values.push(parts_ns as f64 / setup.images as f64);
            out.most_part_calls = out.most_part_calls.max(calls);
        }
    }
    Ok(out)
}

/// The objects of `shape` on `device`, the source filled with [`SOURCE_WORD`], a destination
/// buffer cleared, the texture of the rows changed to the layout of a copy's destination; and the
/// read of the destination the check asks, with its bytes.
fn make(
    device: &GpuDevice,
    shape: Shape,
    setup: &Setup,
) -> Result<(Objects, ReadSource, u64), String> {
    let maker = Maker::new(device)?;
    let places = setup.commands_per_image();
    let limit = device::millis(setup.wait_limit_ms);
    let (objects, read, read_bytes) = match shape {
        Shape::Buffer => {
            let copy = setup.copy_bytes;
            if !copy.is_multiple_of(WORD_BYTES) {
                return Err(format!("a copy of {copy} bytes holds part of a word"));
            }
            let source = maker.buffer(copy * u64::from(setup.copies))?;
            let bytes = copy * places;
            let to = maker.buffer(bytes)?;
            let read = ReadSource::Buffer(BufferRange {
                buffer: BufferRef::Buffer(to),
                offset: 0,
                bytes,
            });
            let objects = Objects {
                source,
                destination: Destination::Buffer(to),
                copy,
                step: copy,
            };
            (objects, read, bytes)
        }
        Shape::Rows => {
            let (step, read_step) = row_steps(device, setup.row_texels);
            let source = maker.buffer(step * u64::from(setup.copies))?;
            let height = u32::try_from(places).map_err(|_| "rows past 32 bits".to_owned())?;
            let texture = maker.texture([setup.row_texels, height], ROWS_FORMAT)?;
            let read = ReadSource::Texture {
                from: TextureRegion::corner(texture),
                extent: [setup.row_texels, height],
                format: ROWS_FORMAT,
            };
            let objects = Objects {
                source,
                destination: Destination::Rows(texture),
                copy: step,
                step,
            };
            (objects, read, read_step * places)
        }
        Shape::Surface => return Err("the surface is no encoding shape".to_owned()),
    };
    device::serve(device)?;
    let source_bytes = objects.step * u64::from(setup.copies);
    device::run_outside(device, limit, |pass| {
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(objects.source),
                offset: 0,
                bytes: source_bytes,
            },
            SOURCE_WORD,
        );
        match objects.destination {
            Destination::Buffer(to) => pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(to),
                    offset: 0,
                    bytes: read_bytes,
                },
                CLEARED_WORD,
            ),
            Destination::Rows(texture) => pass.cuts(&[SyncCut::Layout {
                texture,
                range: FIRST_LEVEL,
                from: Layout::Undefined,
                to: Layout::CopyDestination,
            }]),
        }
        Ok(())
    })?;
    Ok((objects, read, read_bytes))
}

/// Whether every place the copies wrote holds the source's word: each of the `rows` rows of
/// `row` bytes, `row_bytes` apart in `bytes`.
fn arrived(bytes: &[u8], row_bytes: u64, rows: u64, row: u64) -> bool {
    let word = SOURCE_WORD.to_le_bytes();
    (0..rows).all(|r| {
        let start = usize::try_from(r * row_bytes).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::try_from(row).unwrap_or(usize::MAX));
        bytes
            .get(start..end)
            .is_some_and(|place| place.chunks(word.len()).all(|w| w == word))
    })
}

/// Reads the destination back after the last lot: every copy must have arrived.
fn check(
    device: &GpuDevice,
    objects: &Objects,
    read: ReadSource,
    setup: &Setup,
    ring_bytes: u64,
) -> Result<(), String> {
    let limit = device::millis(setup.wait_limit_ms);
    let ring = device
        .create_readback_ring(ONE_CASE, ring_bytes)
        .map_err(|e| format!("the ring of the check: {e}"))?;
    device::ready(device, &ring, limit)?;
    if let Destination::Rows(texture) = objects.destination {
        device::run_outside(device, limit, |pass| {
            pass.cuts(&[SyncCut::Layout {
                texture,
                range: FIRST_LEVEL,
                from: Layout::CopyDestination,
                to: Layout::CopySource,
            }]);
            Ok(())
        })?;
    }
    let (rows, row) = match objects.destination {
        Destination::Buffer(_) => (ONE, objects.copy * setup.commands_per_image()),
        Destination::Rows(_) => (
            setup.commands_per_image(),
            u64::from(setup.row_texels) * ROWS_FORMAT.texel_bytes(),
        ),
    };
    let (bytes, row_bytes) = device::read_back(device, &ring, read, limit)?;
    if arrived(&bytes, row_bytes, rows, row) {
        Ok(())
    } else {
        Err(
            "a copy did not arrive: commands were skipped at their encoding, so the time read is \
             not that of the copies asked; nothing is measured"
                .to_owned(),
        )
    }
}

/// Plays the encoding shape `shape` with `setup` on `topology`: its path, as the command reads it.
pub fn play(shape: Shape, setup: &Setup, topology: &CpuTopology) -> Result<Value, String> {
    let units = u64::from(topology.permitted_units().len());
    let busy = u64::from(setup.parts).saturating_add(ATTACHED_THREADS);
    if busy > units {
        return Err(format!(
            "{}: {busy} busy threads on a machine of {units} units; lower the parts",
            shape.name()
        ));
    }
    let options: DeviceOptions = device::options_for(setup.parts)?;
    if setup.bands > options.tapes.tape.tapes_per_image {
        return Err(format!(
            "{} bands, past the {} tapes of an image (gpu.tape.tapes_per_image)",
            setup.bands, options.tapes.tape.tapes_per_image
        ));
    }
    let device = device::open(&options)?;
    let (objects, read, read_bytes) = make(&device, shape, setup)?;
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
        device: Arc::clone(&device),
        clocks,
        me,
        slot,
        objects,
        lists: Some(device.new_image_tapes()),
        region: 0,
        submitted: 0,
        setup,
        wait_limit: device::millis(setup.wait_limit_ms),
    };
    let played = lots(&mut stage, setup);
    // Dropped in order: the thread attached and the graph, the scheduler; the device after the
    // check.
    drop(stage);
    scheduler.stop();
    let played = played?;
    if played.refused.is_none() {
        check(&device, &objects, read, setup, read_bytes)?;
    }
    let defaults = DeviceOptions::default();
    let table = json!({
        "bands": setup.bands,
        "copies_per_band": setup.copies,
        "parts_asked": setup.parts,
        "images_per_lot": setup.images,
        "source_bytes_per_copy": objects.copy,
        "row_texels": if shape == Shape::Rows { json!(setup.row_texels) } else { Value::Null },
        "image_cases_default": defaults.tapes.pools.image_cases,
        "image_cases_opened": options.tapes.pools.image_cases,
        "max_per_queue_default": defaults.tapes.pools.max_per_queue,
        "max_per_queue_opened": options.tapes.pools.max_per_queue,
        "tapes_per_image": options.tapes.tape.tapes_per_image,
        "adapter": format!("{:?}", device.identity()),
        "copies_checked": played.refused.is_none(),
        "scheduler_config": format!("{scheduler_config:?}"),
    });
    drop(device);
    let refused = played
        .refused
        .as_ref()
        .map(|r| json!({ "lot": r.lot, "image": r.image, "why": r.why }));
    let readings = if played.values.is_empty() {
        Value::Null
    } else {
        json!(played.most_part_calls)
    };
    Ok(json!({
        "path": shape.path(),
        "units_per_lot": setup.images,
        "values": played.values,
        "readings_per_unit": readings,
        "commands_per_unit": setup.commands_per_image(),
        "refused": refused,
        "table": table,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_not_as_asked_is_refused() {
        let good = Reading {
            plans: 1,
            blocks: 1,
            parts_ns: 1,
            part_calls: 1,
        };
        assert_eq!(not_as_asked(&good, 1), None);
        assert!(not_as_asked(&Reading { plans: 2, ..good }, 1).is_some());
        assert!(not_as_asked(&Reading { blocks: 2, ..good }, 1).is_some());
        assert!(
            not_as_asked(
                &Reading {
                    part_calls: 0,
                    ..good
                },
                1
            )
            .is_some()
        );
    }

    #[test]
    fn the_steps_meet_at_their_least_common_multiple() {
        assert_eq!(least_common_multiple(4, 6), 12);
        assert_eq!(least_common_multiple(256, 64), 256);
        assert_eq!(least_common_multiple(0, 16), 16);
    }

    /// Every row must hold the source's word on its written bytes; the bytes past a row, up to
    /// its step, are not read.
    #[test]
    fn a_copy_that_did_not_arrive_is_seen() {
        let word = SOURCE_WORD.to_le_bytes();
        let (rows, row, step) = (3_u64, 8_u64, 16_u64);
        let mut bytes = vec![0_u8; usize::try_from(rows * step).unwrap_or(0)];
        for r in 0..rows {
            for w in 0..row / WORD_BYTES {
                let at = usize::try_from(r * step + w * WORD_BYTES).unwrap_or(0);
                bytes[at..at + word.len()].copy_from_slice(&word);
            }
        }
        assert!(arrived(&bytes, step, rows, row));
        bytes[usize::try_from(step).unwrap_or(0)] ^= 1;
        assert!(!arrived(&bytes, step, rows, row));
        assert!(!arrived(&bytes[..4], step, rows, row));
    }
}
