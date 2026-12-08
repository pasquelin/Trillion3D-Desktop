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
//! nothing between them but the crate's call (the wrapping, the graph and its run are those every
//! measured program of `t3dd_gpu` shares, `bench/timed-gpu`). Nothing else of the image is timed:
//! neither the recording of its tapes, nor the claim of its cases, nor the wait for its value.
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

use std::sync::Arc;

use serde_json::{Value, json};
use t3dd_alloc::declare_account;
use t3dd_base::{ModuleName, NanoDuration};
use t3dd_collections::intern;
use t3dd_gpu::reference::{ALL_LINKS, ReferenceBackend, simulated_adapter, simulated_profile};
use t3dd_gpu::{
    AdapterId, AdapterKind, ApiFamily, BufferDesc, BufferId, BufferRange, BufferRef, BufferUsage,
    DeviceOptions, FloorVerdict, GpuDevice, GpuSystem, ImageTape, ImageTapes, KeptTape, MemoryKind,
    PassHeader, PassRegion,
};
use t3dd_topology::CpuTopology;
use timed_gpu::{
    Bands, GraphNames, ImageGraph, ONE_PER_IMAGE, Reading, machine, not_as_asked, options_for, push,
};

use bench_runner::ParamsReader;

/// The account of the buffer the tapes fill.
const ACCOUNT: &str = "bench.gpu_plan";
/// The names of the graph of an image: the module of its nodes, the graph, the role of the thread
/// of the program attached to the scheduler.
const NAMES: GraphNames = GraphNames {
    module: ModuleName("bench.gpu_plan"),
    graph: "bench.gpu_plan.image",
    attached: "bench.gpu_plan",
};

/// Fixed (structure): the one adapter the reference backend lists, opened by every shape.
const ADAPTER: AdapterId = AdapterId(1);
/// Fixed (structure): the bytes of the word each band fills.
const WORD_BYTES: u64 = 4;
/// Fixed (structure): the first number of pass: a pass is numbered from 1, one per band.
const FIRST_PASS: u32 = 1;
/// Fixed (structure): one reading of the clock for the value of a plan or of a submission: the
/// graph runs each node once per image (`timed_gpu::ONE_PER_IMAGE`).
const ONE_PLAN: u64 = ONE_PER_IMAGE;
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
            bands: params.whole_u32("bands")?,
            parts: params.whole_u32("parts")?,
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

/// A lot refused: the image that did not run as asked, and why. The first image of a device,
/// played before any lot, has no lot (`None`, written `null`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Refused {
    lot: Option<u64>,
    image: u64,
    why: String,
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

/// The bands of a shape, lent to each image: recorded for it (`plain`), or kept from one image
/// to the next (`kept`).
struct ShapeBands {
    shape: Shape,
    device: Arc<GpuDevice>,
    target: BufferId,
    kept: Vec<KeptTape>,
    bands: u32,
}

impl Bands for ShapeBands {
    fn lend(&mut self, tapes: &mut ImageTapes) -> Result<(), String> {
        match self.shape {
            Shape::Plain => {
                for band in 0..self.bands {
                    let tape = band_tape(&self.device, self.target, band)?;
                    push(tapes, ImageTape::Recorded(tape))?;
                }
            }
            Shape::Kept => {
                for kept in self.kept.drain(..) {
                    push(tapes, ImageTape::Kept(kept))?;
                }
            }
        }
        Ok(())
    }

    fn take_back(&mut self, tape: ImageTape) {
        match tape {
            ImageTape::Kept(kept) => self.kept.push(kept),
            ImageTape::Recorded(recorded) => drop(recorded),
        }
    }
}

/// What a shape holds while it plays: the graph of its images and its bands.
struct Stage {
    graph: ImageGraph,
    bands: ShapeBands,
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
    /// One image of the shape (`ImageGraph::image`).
    fn image(&mut self) -> Result<Result<Reading, String>, String> {
        self.graph.image(&mut self.bands)
    }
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
    timed_gpu::threads_fit(setup.parts, topology, shape.name())?;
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
    let graph = ImageGraph::start(
        &device,
        (setup.parts, topology),
        &NAMES,
        setup.wait_limit,
        shape.name(),
    )?;
    let scheduler_config = graph.config_text();
    let mut stage = Stage {
        graph,
        bands: ShapeBands {
            shape,
            device: Arc::clone(&device),
            target,
            kept,
            bands: setup.bands,
        },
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
        "kept_tapes_held": stage.bands.kept.len(),
        "adapter": "the simulated adapter of the reference backend, column Vulkan, every link",
    });
    // Dropped in order: the tapes, the thread attached and the graph, the scheduler (the graph's
    // own order), the device, the system.
    drop(stage);
    drop(device);
    drop(system);
    Ok(Played {
        shape,
        lots: played?,
        table,
        scheduler_config,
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
