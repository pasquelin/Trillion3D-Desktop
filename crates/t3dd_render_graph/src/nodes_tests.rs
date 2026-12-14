//! The tests of the graph of an image on the reference backend (`docs/design/render-graph.md`
//! §3.5, §3.13, §12), each named by the fault it catches.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::ModuleName;
use t3dd_base::test_support::name_key;
use t3dd_gpu::conformance::open_reference;
use t3dd_gpu::test_support::watched_device;
use t3dd_gpu::{
    ApiFamily, BindIndex, GpuDevice, ImageTapesSlot, LoadAction, StoreAction, TextureDesc,
    TextureFormat, TextureId, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, ExclusiveOutcome, ExclusiveTask, NodeKind, NodeSpec,
    RunInput, RunWait, Scheduler, SchedulerConfig, TaskContext, TaskFault, VersionBase,
};
use t3dd_topology::test_support::one_level_machine;

use crate::bind::{CardObject, bind};
use crate::compile::{
    CompileInput, CutsMode, Footprint, FootprintSource, OrderMode, ResourceShape, compile,
};
use crate::declare::{
    ContributionId, ImageBlockId, ImportedTexture, PassSetBuilder, ReadStage, Use,
};
use crate::image::PlanSwitches;
use crate::nodes::{OutputImage, OutputImageParts, image_graph};
use crate::output::{OutputExtent, OutputHooks};
use crate::record::{ImageFacts, PassContext, PassRecord, RecordFault, Stamp};
use crate::version::VersionCell;

/// Fixed (test): the cores of the machine of the scheduler.
const CORES: u16 = 4;
/// Fixed (test): the side of the output of the tests.
const SIDE: u32 = 8;

/// What the nodes of a test say, in their order.
pub(crate) type Log = Arc<Mutex<Vec<&'static str>>>;

/// Writes `what` into `log`.
pub(crate) fn note(log: &Log, what: &'static str) {
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(what);
}

/// A node of the owner that says its name.
struct Says(Log, &'static str);

impl ExclusiveTask for Says {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        note(&self.0, self.1);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The nodes of the owner of the tests: a head, a lock, a notice, each saying its name.
pub(crate) struct Hooks(pub(crate) Log);

impl Hooks {
    /// The node `name` that says it.
    fn node(&self, name: &'static str) -> NodeSpec {
        NodeSpec::new(
            name,
            ModuleName("present"),
            NodeKind::Exclusive(Box::new(Says(Arc::clone(&self.0), name))),
        )
    }
}

impl OutputHooks for Hooks {
    fn head(&self) -> Vec<NodeSpec> {
        vec![self.node("head")]
    }

    fn before_submit(&self) -> Option<NodeSpec> {
        Some(self.node("lock"))
    }

    fn after_submit(&self) -> Vec<NodeSpec> {
        vec![self.node("notice")]
    }
}

/// A clear of the output, stamped by a word of its test, saying it records.
pub(crate) struct Clear {
    pub(crate) log: Log,
    pub(crate) stamp: Arc<AtomicU64>,
    /// The image block it reads, and where it writes the offset it was given.
    pub(crate) block: Option<(ImageBlockId, Arc<AtomicU64>)>,
}

impl PassRecord for Clear {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(self.stamp.load(Ordering::Relaxed))
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        note(&self.log, "record");
        if let Some((id, seen)) = &self.block
            && let Some(address) = ctx.image_block(*id)
        {
            seen.store(address.offset, Ordering::Relaxed);
        }
        Ok(())
    }
}

/// Every resource a kibibyte: shared by the tests of the crate.
pub(crate) struct Flat;

impl FootprintSource for Flat {
    fn footprint(&self, _shape: &ResourceShape) -> Footprint {
        Footprint {
            bytes: 1_024,
            align: 256,
        }
    }
}

/// A target of the reference device, and its view.
pub(crate) fn target(device: &GpuDevice) -> (TextureId, BindIndex) {
    let account = t3dd_alloc::declare_account("render_graph.tests")
        .unwrap_or_else(|error| panic!("an account: {error:?}"));
    let name = t3dd_collections::intern("render_graph.tests.output")
        .unwrap_or_else(|error| panic!("a name: {error:?}"));
    let texture = device
        .create_texture(
            &TextureDesc::one_level(
                [SIDE, SIDE],
                TextureFormat::Rgba8Unorm,
                TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ),
                account,
                name,
            ),
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Texture(texture),
            writable: false,
        })
        .unwrap_or_else(|error| panic!("a view: {error}"));
    (texture, view.index())
}

/// A device of the reference, watched on a scheduler of a machine of the tests.
pub(crate) fn reference() -> (Scheduler, Arc<GpuDevice>) {
    let Ok(Some(pair)) = watched_device(
        &SchedulerConfig::for_tests(1, 1),
        &one_level_machine(CORES),
        &|| open_reference().map(Some),
    ) else {
        panic!("the device of the reference");
    };
    pair
}

/// Runs the graph installed at `slot` once, to its end, from the thread `me`.
pub(crate) fn run_once(me: &mut t3dd_tasks::AttachedThread, slot: t3dd_tasks::GraphSlot) {
    let ticket = me
        .run_graph(slot, Band::Frame, VersionBase(0))
        .unwrap_or_else(|error| panic!("a run: {error}"));
    match me.wait(ticket) {
        Ok(RunWait::Finished(_)) => {}
        other => panic!("the image ended: {other:?}"),
    }
}

/// One output on the reference device, its graph installed on a scheduler.
struct Rig {
    image: Arc<OutputImage>,
    log: Log,
    stamp: Arc<AtomicU64>,
    seen: Arc<AtomicU64>,
    me: t3dd_tasks::AttachedThread,
    slot: t3dd_tasks::GraphSlot,
    // Dropped last.
    _device: Arc<GpuDevice>,
    _scheduler: Scheduler,
}

impl Rig {
    fn new() -> Self {
        Self::with(false)
    }

    /// The rig, its pass reading an image block when `block`.
    fn with(block: bool) -> Self {
        let (scheduler, device) = reference();
        let access = device
            .image_access()
            .unwrap_or_else(|error| panic!("the gate: {error}"));
        let (texture, index) = target(&device);
        let log: Log = Arc::default();
        let stamp = Arc::new(AtomicU64::new(1));
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = builder.import_texture(
            name_key("window"),
            ImportedTexture::Fixed {
                texture,
                version: VersionCell::new(),
            },
            Use::Undefined,
            Use::Sampled(ReadStage::Fragment),
        );
        let camera = builder.image_block(name_key("camera"), 64);
        let seen = Arc::new(AtomicU64::new(u64::MAX));
        let mut pass = builder.pass(name_key("clear"));
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Box::new(Clear {
            log: Arc::clone(&log),
            stamp: Arc::clone(&stamp),
            block: block.then(|| (camera, Arc::clone(&seen))),
        }));
        let set = builder
            .finish()
            .unwrap_or_else(|error| panic!("declared: {error}"));
        let form = compile(
            &[set],
            &CompileInput {
                api: ApiFamily::WebGpu,
                order: OrderMode::Memory,
                cuts: CutsMode::Precise,
                alias: true,
                arena: crate::policy::ArenaScope::Device,
                capacity: [SIDE, SIDE],
                images_in_flight: 1,
                budget_bytes: u64::MAX,
                warn_permille: 250,
                limit_passes: 64,
                limit_resources: 64,
                max_units: 4,
                block_align: 256,
            },
            &Flat,
        )
        .unwrap_or_else(|error| panic!("compiled: {error}"));
        let bound = bind(&form, &[vec![CardObject::Texture { texture, index }]])
            .unwrap_or_else(|error| panic!("bound: {error}"));
        let tapes = ImageTapesSlot::new(&access, form.kept_places())
            .unwrap_or_else(|error| panic!("the case of the tapes: {error}"));
        let image = OutputImage::new(OutputImageParts {
            form,
            bound,
            access,
            slot: tapes,
            claims: Arc::default(),
            extent: OutputExtent::new([SIDE, SIDE]),
            images_in_flight: 1,
            neutral: index,
            switches: PlanSwitches {
                skip_unchanged: true,
                kept: true,
                split: true,
            },
            service: Arc::default(),
            switched_off: &[],
            timing: true,
        });
        let graph = image_graph(
            &scheduler.graph_compiler(),
            &image,
            &Hooks(Arc::clone(&log)),
            ModuleName("render_graph"),
        )
        .unwrap_or_else(|error| panic!("the graph of the image: {error}"));
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("a slot: {error}"));
        if let Err(refused) = scheduler.install_graph(slot, graph) {
            panic!("installed: {}", refused.error);
        }
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("attached: {error}"));
        Self {
            image,
            log,
            stamp,
            seen,
            me,
            slot,
            _device: device,
            _scheduler: scheduler,
        }
    }

    /// Runs one image to its end, and what its nodes said.
    fn image(&mut self) -> Vec<&'static str> {
        // What the point of service of the module does before each image: the regions of the
        // upload ring of the images opened.
        for region in 0..self._device.upload_ring().regions() {
            let _ = self._device.begin_upload_region(region);
        }
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        run_once(&mut self.me, self.slot);
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The nodes of an image run in the order of the card: the head, the recording, the lock just
/// before the submission, the notice after it. Fault seen failing: the lock placed before the
/// encoding.
#[test]
fn image_nodes_in_gpu_order() {
    let mut rig = Rig::new();
    assert_eq!(rig.image(), ["head", "record", "lock", "notice"]);
}

/// An image whose pass did not change takes its kept tape back and records nothing; a changed
/// stamp records it again. Fault seen failing: the tape recorded but never kept, recorded again
/// at every image.
#[test]
fn an_unchanged_pass_takes_its_kept_tape_back() {
    let mut rig = Rig::new();
    let _ = rig.image();
    assert_eq!(rig.image(), ["head", "lock", "notice"], "nothing recorded");
    assert_eq!(rig.image.counts.kept.load(Ordering::Relaxed), 1);
    rig.stamp.store(2, Ordering::Relaxed);
    assert_eq!(rig.image(), ["head", "record", "lock", "notice"]);
    assert_eq!(rig.image.counts.images_lost.load(Ordering::Relaxed), 0);
}

/// A pass names its image block by the address the image took for it, the one the lock of the
/// owner reads to rewrite it. Fault seen failing: the offset of the block in its slice given
/// without the place of the slice in the ring.
#[test]
fn a_pass_reads_its_image_block_where_the_lock_writes_it() {
    let mut rig = Rig::with(true);
    let _ = rig.image();
    assert_eq!(
        rig.image(),
        ["head", "record", "lock", "notice"],
        "a pass that reads a block of the image records at each image"
    );
    let slot = rig
        .image
        .block_slot(name_key("camera"))
        .unwrap_or_else(|| panic!("the block has a slot"));
    let lock = rig.image.block_address(slot);
    assert_eq!(rig.seen.load(Ordering::Relaxed), lock.offset);
}

/// An output image of `set` on `device`, its resources bound to `objects` by rank, its cases
/// claimed through `claims`, compiled under `cuts` for the API of the device.
fn output_image(
    device: &Arc<GpuDevice>,
    set: crate::declare::PassSet,
    objects: &[Vec<CardObject>],
    claims: Arc<AtomicU64>,
    cuts: CutsMode,
) -> Arc<OutputImage> {
    let access = device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate: {error}"));
    let form = compile(
        &[set],
        &CompileInput {
            api: device.capabilities().profile().column,
            order: OrderMode::Memory,
            cuts,
            alias: true,
            arena: crate::policy::ArenaScope::Device,
            capacity: [SIDE, SIDE],
            images_in_flight: 1,
            budget_bytes: u64::MAX,
            warn_permille: 250,
            limit_passes: 64,
            limit_resources: 64,
            max_units: 4,
            block_align: 256,
        },
        &Flat,
    )
    .unwrap_or_else(|error| panic!("compiled: {error}"));
    let bound = bind(&form, objects).unwrap_or_else(|error| panic!("bound: {error}"));
    let tapes = ImageTapesSlot::new(&access, form.kept_places())
        .unwrap_or_else(|error| panic!("the case of the tapes: {error}"));
    OutputImage::new(OutputImageParts {
        form,
        bound,
        access,
        slot: tapes,
        claims,
        extent: OutputExtent::new([SIDE, SIDE]),
        images_in_flight: 1,
        neutral: BindIndex(0),
        switches: PlanSwitches {
            skip_unchanged: true,
            kept: true,
            split: true,
        },
        service: Arc::default(),
        switched_off: &[],
        timing: false,
    })
}

/// A long pass that reads an image block in its first unit alone.
struct FirstReads {
    block: ImageBlockId,
}

impl PassRecord for FirstReads {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        if items.start == 0 {
            let _ = ctx.image_block(self.block);
        }
        // A few draws, so that the pass weighs enough words to be cut.
        for _ in items {
            ctx.recorder().draw(&t3dd_gpu::DrawArgs::default());
        }
        Ok(())
    }
}

/// A long render pass of `items` into the window, reading the block of the image in its first
/// unit, and the window's object.
fn long_pass(device: &GpuDevice, items: u32) -> (crate::declare::PassSet, Vec<Vec<CardObject>>) {
    let (texture, index) = target(device);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture,
            version: VersionCell::new(),
        },
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    let block = builder.image_block(name_key("camera"), 64);
    let mut pass = builder.pass(name_key("long"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.splittable(items);
    pass.record(Box::new(FirstReads { block }));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    (set, vec![vec![CardObject::Texture { texture, index }]])
}

/// Opens every region of the upload ring of `device`, as the point of service does.
fn open_regions(device: &GpuDevice) {
    for region in 0..device.upload_ring().regions() {
        let _ = device.begin_upload_region(region);
    }
}

/// One image of `image` played node by node on the thread of the test: the plan, each unit
/// recorded in order, the gathering; the tapes of the units given back to the caller first when
/// `take` is set.
fn play(image: &OutputImage, device: &GpuDevice, take: bool) -> Vec<t3dd_gpu::CommandTape> {
    open_regions(device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    let facts = image.facts();
    let units = image.unit_count();
    for block in 0..units {
        image.record(block, Some(device), facts);
    }
    let tapes = if take {
        (0..units)
            .filter_map(|block| image.take_tape(block))
            .collect()
    } else {
        Vec::new()
    };
    let _ = image.gather();
    tapes
}

/// A pass cut into units poses the cuts of its entry at its first unit and those of its exit at
/// its last, never at each. Fault seen failing: each unit posing every cut of the pass, the
/// barriers repeated as many times as units.
#[test]
fn a_pass_cut_into_units_poses_its_cuts_once() {
    let (_scheduler, device) = reference();
    let (set, objects) = long_pass(&device, 64);
    let image = output_image(&device, set, &objects, Arc::default(), CutsMode::Coarse);
    image.set_switches(PlanSwitches {
        skip_unchanged: true,
        kept: false,
        split: true,
    });
    let _ = play(&image, &device, false);
    let tapes = play(&image, &device, true);
    assert!(tapes.len() > 1, "the pass is cut: {}", tapes.len());
    let cuts: Vec<usize> = tapes
        .iter()
        .map(|tape| {
            tape.read()
                .filter(|(opcode, _)| *opcode == t3dd_gpu::Opcode::Cuts)
                .count()
        })
        .collect();
    assert!(cuts.first().is_some_and(|&count| count > 0), "{cuts:?}");
    assert!(cuts.last().is_some_and(|&count| count > 0), "{cuts:?}");
    let middle = &cuts[1..cuts.len() - 1];
    assert!(middle.iter().all(|&count| count == 0), "{cuts:?}");
}

/// A pass cut into units of which only the first reads a block of the image is not kept: the
/// block read by any unit counts. Fault seen failing: the flag written by each unit, the last one
/// that read nothing clearing it, the tape that names the ring kept and taken back.
#[test]
fn a_block_read_by_any_unit_keeps_no_tape() {
    let (_scheduler, device) = reference();
    let (set, objects) = long_pass(&device, 64);
    let image = output_image(&device, set, &objects, Arc::default(), CutsMode::Precise);
    for _ in 0..4 {
        let _ = play(&image, &device, false);
    }
    assert_eq!(
        image.decision(0),
        Some(crate::image::PassDecision::Record),
        "a pass that reads a block records at each image"
    );
}

/// An image lost after its cases were claimed gives its claim back: the next image takes the
/// same region. Fault seen failing: the count of the claims raised by a lost image, the rotation
/// of the regions skipping one.
#[test]
fn a_lost_image_gives_its_claim_back() {
    let (_scheduler, device) = reference();
    let (texture, index) = target(&device);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture,
            version: VersionCell::new(),
        },
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    // A block past what a region of the ring holds: the head of the image is refused.
    let too_large = u32::MAX / 2;
    builder.image_block(name_key("huge"), too_large);
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Clear {
        log: Log::default(),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let claims = Arc::new(AtomicU64::new(0));
    let image = output_image(
        &device,
        set,
        &[vec![CardObject::Texture { texture, index }]],
        Arc::clone(&claims),
        CutsMode::Precise,
    );
    open_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::EndRun);
    assert_eq!(claims.load(Ordering::Relaxed), 0, "the claim given back");
    assert_eq!(image.counts.images_lost.load(Ordering::Relaxed), 1);
}

/// While an image holds the state of its nodes, a pass is switched and the decisions of the last
/// image are read: neither waits for the image nor says « unknown » or « none ». Fault seen
/// failing: the switch refused as an unknown pass, the decisions read « none », while an image
/// ran.
#[test]
fn switches_and_decisions_are_read_while_an_image_runs() {
    let mut rig = Rig::new();
    let _ = rig.image();
    let image = Arc::clone(&rig.image);
    image.holding_the_state(|| {
        assert_eq!(image.decision(0), Some(crate::image::PassDecision::Record));
        assert!(matches!(
            image.switch_pass(name_key("clear"), true),
            Err(crate::RenderGraphError::NotOptional { .. })
        ));
    });
}

/// A pass of a stamp of its own that records one draw.
struct Quiet;

impl PassRecord for Quiet {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        ctx.recorder().draw(&t3dd_gpu::DrawArgs::default());
        Ok(())
    }
}

/// Once warm, an image allocates nothing in the three nodes of the graph — the plan, the
/// recording of each unit, the gathering — over a window of a hundred images, with passes
/// recorded and an optional pass skipped. Fault seen failing: a list of the units made at each
/// image.
#[test]
fn image_graph_allocates_nothing_once_warm() {
    let (_scheduler, device) = reference();
    let (texture, index) = target(&device);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture,
            version: VersionCell::new(),
        },
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    // Passes that write no log: what the author does in `record` is its own (§6).
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Quiet));
    let mut pass = builder.pass(name_key("glow"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.optional();
    pass.record(Box::new(Quiet));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let image = output_image(
        &device,
        set,
        &[vec![CardObject::Texture { texture, index }]],
        Arc::default(),
        CutsMode::Precise,
    );
    assert!(image.switch_pass(name_key("glow"), true).is_ok());
    // Every pass records at each image: what is measured is the recording itself.
    image.set_switches(PlanSwitches {
        skip_unchanged: true,
        kept: false,
        split: true,
    });
    for _ in 0..4 {
        let _ = play(&image, &device, false);
    }
    let counted = allocation_counter::measure(|| {
        for _ in 0..100 {
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            let facts = image.facts();
            for block in 0..image.unit_count() {
                image.record(block, Some(&device), facts);
            }
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
        }
    });
    assert_eq!(
        counted.count_total, 0,
        "the nodes of an image allocate nothing"
    );
}
