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
use crate::record::{ImageFacts, NeutralObjects, PassContext, PassRecord, RecordFault, Stamp};
use crate::version::VersionCell;

/// Fixed (test): the cores of the machine of the scheduler.
const CORES: u16 = 4;
/// Fixed (test): the neutral objects of the output images of the tests, apart from every
/// object and every view the tests make.
const NEUTRAL: NeutralObjects = NeutralObjects {
    texture: TextureId::from_raw(t3dd_base::RawHandle::new(
        u32::MAX - 1,
        core::num::NonZeroU32::MIN,
    )),
    texture_index: BindIndex(u32::MAX - 1),
    buffer: t3dd_gpu::BufferId::from_raw(t3dd_base::RawHandle::new(
        u32::MAX - 2,
        core::num::NonZeroU32::MIN,
    )),
    buffer_index: BindIndex(u32::MAX - 2),
    buffer_bytes: 256,
};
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
                regions: 2,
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
            neutral: NeutralObjects {
                texture,
                texture_index: index,
                ..NEUTRAL
            },
            switches: PlanSwitches {
                skip_unchanged: true,
                kept: true,
                split: true,
            },
            service: Arc::default(),
            switched_off: &[],
            timing: true,
            takes_over: false,
            timing_images: 8,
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
    output_image_of(device, set, objects, claims, cuts, 4)
}

/// `output_image`, the long passes cut into at most `max_units` units.
fn output_image_of(
    device: &Arc<GpuDevice>,
    set: crate::declare::PassSet,
    objects: &[Vec<CardObject>],
    claims: Arc<AtomicU64>,
    cuts: CutsMode,
    max_units: u32,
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
            regions: 2,
            budget_bytes: u64::MAX,
            warn_permille: 250,
            limit_passes: 64,
            limit_resources: 64,
            max_units,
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
        neutral: NEUTRAL,
        switches: PlanSwitches {
            skip_unchanged: true,
            kept: true,
            split: true,
        },
        service: Arc::default(),
        switched_off: &[],
        timing: false,
        takes_over: false,
        timing_images: 8,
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
pub(crate) fn play(
    image: &OutputImage,
    device: &GpuDevice,
    take: bool,
) -> Vec<t3dd_gpu::CommandTape> {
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

/// A window imported of a version, its object and its cell.
fn versioned_window(
    device: &GpuDevice,
    builder: &mut PassSetBuilder,
) -> (
    crate::declare::DeclaredTexture,
    Vec<CardObject>,
    VersionCell,
) {
    let (texture, index) = target(device);
    let version = VersionCell::new();
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture,
            version: version.clone(),
        },
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    (out, vec![CardObject::Texture { texture, index }], version)
}

/// A pass that faults while `fault` is set.
struct Faults {
    fault: Arc<core::sync::atomic::AtomicBool>,
}

impl PassRecord for Faults {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        if self.fault.load(Ordering::Relaxed) {
            return Err(RecordFault {
                code: crate::codes::UNKNOWN_RESOURCE,
            });
        }
        Ok(())
    }
}

/// A clear of a versioned window by a pass that faults on demand.
fn faulting_clear(
    device: &Arc<GpuDevice>,
) -> (Arc<OutputImage>, Arc<core::sync::atomic::AtomicBool>) {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let (out, objects, _) = versioned_window(device, &mut builder);
    let fault = Arc::new(core::sync::atomic::AtomicBool::new(false));
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Faults {
        fault: Arc::clone(&fault),
    }));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let image = output_image(device, set, &[objects], Arc::default(), CutsMode::Precise);
    image.set_switches(PlanSwitches {
        skip_unchanged: true,
        kept: false,
        split: true,
    });
    (image, fault)
}

/// What a reading pass was given at its last recording: the index and the object of a texture
/// and of a buffer, the range of the buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Given {
    texture_index: Option<BindIndex>,
    texture: Option<TextureId>,
    buffer_index: Option<BindIndex>,
    buffer: Option<t3dd_gpu::BufferId>,
    range: Option<t3dd_gpu::BufferRange>,
}

/// A pass that reads a texture and a buffer and notes what it was given for them.
struct Reads {
    texture: crate::declare::UseToken,
    buffer: crate::declare::BufferRead,
    given: Arc<Mutex<Given>>,
}

impl PassRecord for Reads {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let given = Given {
            texture_index: Some(ctx.bind(self.texture)),
            texture: ctx.texture(self.texture),
            buffer_index: Some(ctx.bind(self.buffer.token())),
            buffer: ctx.buffer(self.buffer.token()),
            range: ctx.range(self.buffer),
        };
        *self.given.lock().unwrap_or_else(PoisonError::into_inner) = given;
        Ok(())
    }
}

/// A buffer of the reference device and its view.
fn buffer(device: &GpuDevice) -> CardObject {
    let account = t3dd_alloc::declare_account("render_graph.tests")
        .unwrap_or_else(|error| panic!("an account: {error:?}"));
    let name = t3dd_collections::intern("render_graph.tests.buffer")
        .unwrap_or_else(|error| panic!("a name: {error:?}"));
    let bytes = 64;
    let buffer = device
        .create_buffer(
            &t3dd_gpu::BufferDesc {
                bytes,
                kind: t3dd_gpu::MemoryKind::Device,
                usage: t3dd_gpu::BufferUsage::SHADER_READ,
                account,
                name,
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: false,
        })
        .unwrap_or_else(|error| panic!("a view: {error}"));
    CardObject::Buffer {
        buffer,
        index: view.index(),
        bytes,
    }
}

/// An import whose producer is gone is read through the neutral object of its kind, at each
/// image, until it is back: the neutral texture for a texture, the neutral buffer for a buffer,
/// by `bind` and `range`; a copy is never given a neutral object (`texture` and `buffer` refuse
/// it, counted), and the passes that write it or copy from it are skipped; no image is lost.
/// Fault seen failing: the lost import bound by its own index, the pass reading an image of a
/// process gone; a lost buffer given the index of a texture; a copy from a lost import given the
/// neutral texture of one texel for an extent it does not have; the pass that writes it recorded
/// against an object gone.
#[test]
fn a_lost_import_from_another_process_reads_the_neutral_texture() {
    let (_scheduler, device) = reference();
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let (window, mut objects, window_version) = versioned_window(&device, &mut builder);
    let data_version = VersionCell::new();
    let data_object = buffer(&device);
    let data_buffer = match data_object {
        CardObject::Buffer { buffer, .. } => buffer,
        CardObject::Texture { .. } => panic!("a buffer"),
    };
    let data = builder.import_buffer(
        name_key("data"),
        crate::declare::ImportedBuffer::Fixed {
            buffer: data_buffer,
            version: data_version.clone(),
        },
        Use::StorageRead(ReadStage::Fragment),
        Use::StorageRead(ReadStage::Fragment),
    );
    let (shown_texture, shown_index) = target(&device);
    let shown = builder.import_texture(
        name_key("shown"),
        ImportedTexture::Fixed {
            texture: shown_texture,
            version: VersionCell::new(),
        },
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    let mut pass = builder.pass(name_key("paint"));
    pass.color(window, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Clear {
        log: Arc::default(),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let given = Arc::new(Mutex::new(Given::default()));
    let mut pass = builder.pass(name_key("look"));
    let texture = pass.sample(window, ReadStage::Fragment, None).token();
    let read = pass.storage_read_buffer(data, ReadStage::Fragment);
    pass.color(shown, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Reads {
        texture,
        buffer: read,
        given: Arc::clone(&given),
    }));
    let mut pass = builder.pass(name_key("grab"));
    pass.copy_from(crate::declare::DeclaredResource::Texture(window));
    pass.copy_to(crate::declare::DeclaredResource::Texture(shown));
    pass.record(Box::new(Clear {
        log: Arc::default(),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let own = match objects.first() {
        Some(&CardObject::Texture { texture, index }) => (texture, index),
        _ => panic!("the window"),
    };
    objects.truncate(1);
    let image = output_image(
        &device,
        set,
        &[
            objects,
            vec![data_object],
            vec![CardObject::Texture {
                texture: shown_texture,
                index: shown_index,
            }],
        ],
        Arc::default(),
        CutsMode::Precise,
    );
    let at = |pass: &str| {
        image
            .form()
            .pass_names()
            .position(|name| name == name_key(pass))
            .unwrap_or_else(|| panic!("the pass {pass}"))
    };
    let (paint, grab) = (at("paint"), at("grab"));
    let seen = || *given.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = play(&image, &device, false);
    let first = seen();
    assert_eq!(first.texture, Some(own.0));
    assert_eq!(first.texture_index, Some(own.1));
    assert_eq!(first.buffer, Some(data_buffer));
    window_version.mark_lost();
    data_version.mark_lost();
    let _ = play(&image, &device, false);
    let lost = seen();
    assert_eq!(lost.texture_index, Some(NEUTRAL.texture_index));
    assert_eq!(
        lost.texture, None,
        "a copy is never given the neutral texture"
    );
    assert_eq!(lost.buffer_index, Some(NEUTRAL.buffer_index), "a buffer");
    assert_eq!(lost.buffer, None, "nor the neutral buffer");
    assert_eq!(
        lost.range,
        Some(t3dd_gpu::BufferRange {
            buffer: t3dd_gpu::BufferRef::Buffer(NEUTRAL.buffer),
            offset: 0,
            bytes: NEUTRAL.buffer_bytes,
        })
    );
    for skipped in [paint, grab] {
        assert_eq!(
            image.decision(skipped),
            Some(crate::image::PassDecision::Skip(
                crate::image::SkipReason::ImportLost
            )),
            "a write to a lost import, a copy from it"
        );
    }
    assert_eq!(image.counts.images_lost.load(Ordering::Relaxed), 0);
    assert_eq!(
        image.counts.tokens_refused.load(Ordering::Relaxed),
        2,
        "the texture and the buffer asked for a copy, refused"
    );
    window_version.publish(2);
    data_version.publish(2);
    let _ = play(&image, &device, false);
    assert_eq!(seen(), first, "its own objects again");
    for back in [paint, grab] {
        assert_eq!(
            image.decision(back),
            Some(crate::image::PassDecision::Record)
        );
    }
}

/// A recording that faults loses its image when what it writes leaves the graph, and that image
/// only: the next one passes. Fault seen failing: the fault kept from one image to the next, or
/// a pass at fault submitted half recorded.
#[test]
fn a_refused_tape_loses_one_image_at_most() {
    let (_scheduler, device) = reference();
    let (image, fault) = faulting_clear(&device);
    let _ = play(&image, &device, false);
    fault.store(true, Ordering::Relaxed);
    open_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    let facts = image.facts();
    for block in 0..image.unit_count() {
        image.record(block, Some(&device), facts);
    }
    assert_eq!(
        image.gather(),
        ExclusiveOutcome::EndRun,
        "the image is lost"
    );
    assert_eq!(image.counts.images_lost.load(Ordering::Relaxed), 1);
    fault.store(false, Ordering::Relaxed);
    open_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    let facts = image.facts();
    for block in 0..image.unit_count() {
        image.record(block, Some(&device), facts);
    }
    assert_eq!(
        image.gather(),
        ExclusiveOutcome::Continue,
        "the next one passes"
    );
    assert_eq!(image.counts.images_lost.load(Ordering::Relaxed), 1);
}

/// A long pass whose items record the ranges they were given.
struct Ranges(Arc<Mutex<Vec<(u32, u32)>>>);

impl PassRecord for Ranges {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        if let Ok(mut ranges) = self.0.lock() {
            ranges.push((items.start, items.end));
        }
        for _ in items {
            ctx.recorder().draw(&t3dd_gpu::DrawArgs::default());
        }
        Ok(())
    }
}

/// A long pass is cut into as many units as the participants of the machine allow, at most, its
/// items shared contiguously in the order of submission whatever the order the units recorded in:
/// at one participant one unit, at four four. Fault seen failing: the units cut without regard
/// for the participants, the items of a unit taken by its rank of recording.
#[test]
fn recording_spreads_over_participants() {
    let (_scheduler, device) = reference();
    for (participants, units) in [(1u32, 1u32), (4, 4)] {
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let (out, objects, _) = versioned_window(&device, &mut builder);
        let mut pass = builder.pass(name_key("long"));
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.splittable(64);
        pass.record(Box::new(Ranges(Arc::clone(&ranges))));
        let set = builder
            .finish()
            .unwrap_or_else(|error| panic!("declared: {error}"));
        let image = output_image_of(
            &device,
            set,
            core::slice::from_ref(&objects),
            Arc::default(),
            CutsMode::Precise,
            participants,
        );
        image.set_switches(PlanSwitches {
            skip_unchanged: true,
            kept: false,
            split: true,
        });
        let _ = play(&image, &device, false);
        if let Ok(mut ranges) = ranges.lock() {
            ranges.clear();
        }
        // The units recorded last first, as workers may take them.
        open_regions(&device);
        assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
        let facts = image.facts();
        assert_eq!(image.unit_count(), units, "{participants} participants");
        for block in (0..image.unit_count()).rev() {
            image.record(block, Some(&device), facts);
        }
        let mut seen = ranges
            .lock()
            .map(|ranges| ranges.clone())
            .unwrap_or_default();
        seen.reverse();
        let mut next = 0;
        for (start, end) in &seen {
            assert_eq!(*start, next, "{seen:?}");
            next = *end;
        }
        assert_eq!(next, 64, "every item once: {seen:?}");
        assert_eq!(image.gather(), ExclusiveOutcome::Continue);
    }
}

/// Every pass that reads the block of the camera is given the address the lock of the owner
/// reads to rewrite it at the image: one address, whichever pass. Fault seen failing: each pass
/// given an address of its own slice.
#[test]
fn lock_node_rewrites_the_camera_block_seen_by_every_pass() {
    let (_scheduler, device) = reference();
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let (out, objects, _) = versioned_window(&device, &mut builder);
    let camera = builder.image_block(name_key("camera"), 64);
    let seen: Vec<Arc<AtomicU64>> = (0..2).map(|_| Arc::new(AtomicU64::new(u64::MAX))).collect();
    for (rank, seen) in seen.iter().enumerate() {
        let mut pass = builder.pass(name_key(&format!("reads{rank}")));
        let load = if rank == 0 {
            LoadAction::Clear([0.0; 4])
        } else {
            LoadAction::Load
        };
        pass.color(out, load, StoreAction::Store);
        pass.record(Box::new(Clear {
            log: Log::default(),
            stamp: Arc::new(AtomicU64::new(1)),
            block: Some((camera, Arc::clone(seen))),
        }));
    }
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let image = output_image(
        &device,
        set,
        core::slice::from_ref(&objects),
        Arc::default(),
        CutsMode::Precise,
    );
    let slot = image
        .block_slot(name_key("camera"))
        .unwrap_or_else(|| panic!("the camera has a slot"));
    open_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    let facts = image.facts();
    for block in 0..image.unit_count() {
        image.record(block, Some(&device), facts);
    }
    // What the lock of the owner reads, between the encoding and the submission.
    let lock = image.block_address(slot);
    for seen in &seen {
        assert_eq!(seen.load(Ordering::Relaxed), lock.offset);
    }
    assert_eq!(image.gather(), ExclusiveOutcome::Continue);
}

/// Once warm, the nodes allocate nothing either when the kept tapes are taken back and a pass
/// reads the block of the image at each image. Fault seen failing: a kept tape taken back through
/// a list made at each image.
#[test]
fn image_graph_allocates_nothing_with_kept_tapes_and_a_block() {
    let (_scheduler, device) = reference();
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let (out, objects, _) = versioned_window(&device, &mut builder);
    let camera = builder.image_block(name_key("camera"), 64);
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Quiet));
    let mut pass = builder.pass(name_key("camera"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.record(Box::new(FirstReads { block: camera }));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let image = output_image(
        &device,
        set,
        core::slice::from_ref(&objects),
        Arc::default(),
        CutsMode::Precise,
    );
    for _ in 0..4 {
        let _ = play(&image, &device, false);
    }
    let mut total = 0;
    for _ in 0..100 {
        open_regions(&device);
        let counted = allocation_counter::measure(|| {
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            let facts = image.facts();
            for block in 0..image.unit_count() {
                image.record(block, Some(&device), facts);
            }
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
        });
        total += counted.count_total;
    }
    assert!(
        image.counts.kept.load(Ordering::Relaxed) > 0,
        "the clear taken back"
    );
    assert_eq!(total, 0, "the nodes of an image allocate nothing");
}
