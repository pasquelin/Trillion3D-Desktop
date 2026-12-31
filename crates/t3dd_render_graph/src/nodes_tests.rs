//! The tests of the graph of an image on the reference backend (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/002-architecture.md`
//! §3.5, §3.13, §12), each named by the fault it catches.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{allocations_of, handle_at, name_key};
use t3dd_base::{HasErrorCode, ModuleName};
use t3dd_gpu::conformance::{open_reference_with, service_point};
use t3dd_gpu::test_support::watched_device;
use t3dd_gpu::{
    ApiFamily, BindIndex, GpuDevice, ImageTapesSlot, LoadAction, StoreAction, TextureDesc,
    TextureFormat, TextureId, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_tasks::{
    Band, ExclusiveOutcome, ExclusiveTask, NodeKind, NodeSpec, RunInput, RunWait, Scheduler,
    SchedulerConfig, TaskContext, TaskFault, VersionBase,
};
use t3dd_topology::test_support::one_level_machine;

use crate::bind::{CardObject, bind};
use crate::compile::{CompileInput, CutsMode, OrderMode, compile};
use crate::declare::{ImageBlockId, ImportedTexture, PassSetBuilder, ReadStage, Use};
use crate::graphs::open_upload_regions;
use crate::graphs_tests::fixed_window;
use crate::image_tests::small_input;
use crate::nodes::{OutputImage, OutputImageParts, image_graph};
use crate::output::{ImageLoss, OutputExtent, OutputHooks, OutputOutcome};
use crate::record::{
    ImageBlockAddress, ImageFacts, NeutralObjects, PassContext, PassRecord, RecordFault, Stamp,
};
use crate::test_kit::{
    Flat, Owner, SWITCHES, ShownWindow, WITHOUT_KEPT, attach, clear_pass, copy_pass, declared,
    install, test_account, test_name,
};
use crate::version::VersionCell;

/// Fixed (test): the neutral objects of the output images of the tests, apart from every
/// object and every view the tests make.
const NEUTRAL: NeutralObjects = NeutralObjects {
    texture: TextureId::from_raw(handle_at(u32::MAX - 1)),
    texture_index: BindIndex(u32::MAX - 1),
    buffer: t3dd_gpu::BufferId::from_raw(handle_at(u32::MAX - 2)),
    buffer_index: BindIndex(u32::MAX - 2),
    buffer_bytes: 256,
};
/// Fixed (test): the images a form of the tests loses in a row before it is given up.
const LOST_IMAGES: u32 = 2;
/// Fixed (test): the side of the output of the tests.
const SIDE: u32 = 8;

/// What the nodes of a test say, in their order.
pub(crate) type Log = Arc<Mutex<Vec<&'static str>>>;

/// Writes `what` into `log`.
pub(crate) fn note(log: &Log, what: &'static str) {
    log.locked().push(what);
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
    fn head(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        vec![self.node("head")]
    }

    fn before_submit(&self, _image: &Arc<OutputImage>) -> Option<NodeSpec> {
        Some(self.node("lock"))
    }

    fn after_submit(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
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

impl Clear {
    /// A clear that says it records into `log`, stamped `stamp`, reading no block.
    pub(crate) fn stamped(log: &Log, stamp: u64) -> Box<Self> {
        Box::new(Self {
            log: Arc::clone(log),
            stamp: Arc::new(AtomicU64::new(stamp)),
            block: None,
        })
    }

    /// A clear that says it records into `log`, of a stamp that never changes.
    pub(crate) fn of(log: &Log) -> Box<Self> {
        Self::stamped(log, 1)
    }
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

/// A target of the reference device, and its view.
pub(crate) fn target(device: &GpuDevice) -> (TextureId, BindIndex) {
    let account = test_account();
    let name = test_name("render_graph.tests.output");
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
    reference_with(&t3dd_gpu::DeviceOptions::default())
}

/// [`reference`], opened with `options`, served once, as the module serves its device before the
/// first image: a shader may read its upload ring.
pub(crate) fn reference_with(options: &t3dd_gpu::DeviceOptions) -> (Scheduler, Arc<GpuDevice>) {
    let pair = unserved_with(options);
    service_point(&pair.1).unwrap_or_else(|error| panic!("a service point: {error}"));
    pair
}

/// A device of the reference opened with `options`, no service point played on it yet.
fn unserved_with(options: &t3dd_gpu::DeviceOptions) -> (Scheduler, Arc<GpuDevice>) {
    let Ok(Some(pair)) = watched_device(
        &SchedulerConfig::for_tests(1, 1),
        &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        &|| open_reference_with(options).map(Some),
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

/// What a [`Rig`] shares with its pass.
struct RigWords<'a> {
    log: &'a Log,
    stamp: &'a Arc<AtomicU64>,
    seen: &'a Arc<AtomicU64>,
}

/// One output on the reference device, its graph installed on a scheduler.
struct Rig {
    image: Arc<OutputImage>,
    /// How its images end, as the owner of the output reads it.
    outcome: OutputOutcome,
    log: Log,
    stamp: Arc<AtomicU64>,
    seen: Arc<AtomicU64>,
    /// The module of the graph, whose service each image with blocks asks.
    owner: Owner,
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
        Self::of(64, |rig, camera| {
            Box::new(Clear {
                log: Arc::clone(rig.log),
                stamp: Arc::clone(rig.stamp),
                block: block.then(|| (camera, Arc::clone(rig.seen))),
            })
        })
    }

    /// The rig, its image block of `block_bytes`, its one pass recorded by what `record` makes.
    fn of(
        block_bytes: u32,
        record: impl FnOnce(&RigWords<'_>, ImageBlockId) -> Box<dyn PassRecord>,
    ) -> Self {
        Self::followed_by(None, block_bytes, record)
    }

    /// The same, a second pass recorded by `over` drawing over the first one, where there is one.
    fn followed_by(
        over: Option<Box<dyn PassRecord>>,
        block_bytes: u32,
        record: impl FnOnce(&RigWords<'_>, ImageBlockId) -> Box<dyn PassRecord>,
    ) -> Self {
        let (scheduler, device) = reference();
        let access = device
            .image_access()
            .unwrap_or_else(|error| panic!("the gate: {error}"));
        let (texture, index) = target(&device);
        let log: Log = Arc::default();
        let stamp = Arc::new(AtomicU64::new(1));
        let (mut builder, out) = fixed_window(texture, VersionCell::new());
        let camera = builder.image_block(name_key("camera"), block_bytes);
        let seen = Arc::new(AtomicU64::new(u64::MAX));
        let words = RigWords {
            log: &log,
            stamp: &stamp,
            seen: &seen,
        };
        clear_pass(&mut builder, "clear", out, record(&words, camera));
        if let Some(over) = over {
            let mut pass = builder.pass(name_key("over"));
            pass.color(out, LoadAction::Load, StoreAction::Store);
            pass.record(over);
        }
        let set = declared(builder);
        let form = compile(
            &[set],
            &CompileInput {
                order: OrderMode::Memory,
                capacity: [SIDE, SIDE],
                images_in_flight: 1,
                ..small_input(ApiFamily::WebGpu)
            },
            &Flat,
        )
        .unwrap_or_else(|error| panic!("compiled: {error}"));
        let bound = bind(&form, &[vec![CardObject::Texture { texture, index }]])
            .unwrap_or_else(|error| panic!("bound: {error}"));
        let owner = Owner::on(&scheduler);
        let outcome = OutputOutcome::new(LOST_IMAGES);
        let tapes = ImageTapesSlot::reporting(&access, form.kept_places(), outcome.tapes())
            .unwrap_or_else(|error| panic!("the case of the tapes: {error}"));
        let image = OutputImage::new(OutputImageParts {
            number: 1,
            outcome: outcome.clone(),
            form,
            bound,
            access,
            slot: tapes,
            claims: Arc::default(),
            extent: OutputExtent::new([SIDE, SIDE], Arc::default()),
            images_in_flight: 1,
            neutral: NeutralObjects {
                texture,
                texture_index: index,
                ..NEUTRAL
            },
            neutral_filled: Arc::new(AtomicBool::new(true)),
            switches: SWITCHES,
            service: Arc::new(OnceLock::from(owner.service.clone())),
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
        let slot = install(&scheduler, graph);
        let me = attach(&scheduler);
        Self {
            image,
            outcome,
            log,
            stamp,
            seen,
            owner,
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
        open_upload_regions(&self._device);
        self.image_unserved()
    }

    /// The same, no point of service before the image.
    fn image_unserved(&mut self) -> Vec<&'static str> {
        self.log.locked().clear();
        run_once(&mut self.me, self.slot);
        self.log.locked().clone()
    }
}

/// The nodes of an image run in the order of the card: the head, the recording, the lock just
/// before the submission, the notice after it. An image whose pass did not change takes its kept
/// tape back and records nothing; a changed stamp records it again. Faults seen failing: the lock
/// placed before the encoding; the tape recorded but never kept, recorded again at every image.
#[test]
fn an_unchanged_pass_takes_its_kept_tape_back() {
    let mut rig = Rig::new();
    assert_eq!(rig.image(), ["head", "record", "lock", "notice"]);
    assert_eq!(rig.image(), ["head", "lock", "notice"], "nothing recorded");
    assert_eq!(rig.image.counts.kept.load(Ordering::Relaxed), 1);
    rig.stamp.store(2, Ordering::Relaxed);
    assert_eq!(rig.image(), ["head", "record", "lock", "notice"]);
    assert_eq!(rig.image.counts.images_lost.load(Ordering::Relaxed), 0);
}

/// What the settings of the times put in a tape changed: a kept tape is recorded again, once, so that
/// an unchanged pass is timed as asked. Fault seen failing: the tape taken back as it was recorded, the
/// change seen by the passes that change alone.
#[test]
fn a_kept_tape_is_recorded_again_when_its_timing_changes() {
    let mut rig = Rig::new();
    let _ = rig.image();
    assert_eq!(rig.image(), ["head", "lock", "notice"], "nothing recorded");
    t3dd_gpu::test_support::carry_timing(
        &rig._device,
        &t3dd_gpu::GpuTimingSettings {
            split_passes: true,
            ..Default::default()
        },
    );
    assert_eq!(rig.image(), ["head", "record", "lock", "notice"]);
    assert_eq!(rig.image(), ["head", "lock", "notice"], "once");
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

/// A pass that reads its image block and uploads `bytes` more, saying whether the ring took them.
struct Sends {
    log: Log,
    block: ImageBlockId,
    bytes: usize,
    /// Whether an upload refused fails the pass, and loses its image.
    fails: bool,
}

impl PassRecord for Sends {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let _ = ctx.image_block(self.block);
        let sent = ctx.recorder().upload(self.bytes, &mut |_| {});
        note(&self.log, if sent.is_ok() { "sent" } else { "refused" });
        match sent {
            Err(error) if self.fails => Err(RecordFault { code: error.code() }),
            _ => Ok(()),
        }
    }
}

/// Fixed (test): the images a rig plays for its ring to grow: more than a change takes.
const GROWING_IMAGES: usize = 8;

/// A pass that uploads a few bytes in the region of its image and reads no image block, saying
/// whether the ring took them.
struct SendsAlone(Log);

impl PassRecord for SendsAlone {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let sent = ctx.recorder().upload(16, &mut |_| {});
        note(&self.0, if sent.is_ok() { "sent" } else { "refused" });
        Ok(())
    }
}

/// What an image whose region is open says, its pass being a [`SendsAlone`].
const SENT: [&str; 4] = ["head", "sent", "lock", "notice"];

/// Holds the main queue of the reference device `device` (`held`): a submission executes, the card
/// never reaches its value; let go, the card reaches every value submitted.
pub(crate) fn hold_the_card(device: &GpuDevice, held: bool) {
    let card = device
        .realization()
        .downcast_ref::<t3dd_gpu::reference::ReferenceDevice>()
        .unwrap_or_else(|| panic!("the reference device"));
    let main = device.queues().native(t3dd_gpu::QueueRole::Main);
    card.hold_queue(main, held);
    if !held {
        card.simulate_progress(main, u64::MAX);
    }
}

/// The region of an image is open when it records, no point of service having run since the image that
/// held it ended on the card (request 162): an image after another, the card done with each, and none is
/// recorded in a region nobody opened. Fault seen failing: the region opened at the point of service
/// alone, every command that takes from it skipped, the image shown black.
#[test]
fn an_image_opens_its_region_without_a_point_of_service() {
    let mut rig = Rig::of(0, |rig, _| Box::new(SendsAlone(Arc::clone(rig.log))));
    let images = 3 * rig._device.upload_ring().regions();
    for image in 0..images {
        assert_eq!(rig.image_unserved(), SENT, "image {image}");
    }
    assert_eq!(rig.image.counts.images_lost.load(Ordering::Relaxed), 0);
}

/// A form without image blocks whose region the card still reads loses its image, counted, before
/// anything is recorded: the window keeps the last good one (request 162). The next image takes the same
/// region, once the card is done with it. Fault seen failing: the image submitted all the same, its
/// commands skipped.
#[test]
fn an_image_whose_region_the_card_still_reads_is_lost() {
    let mut rig = Rig::of(0, |rig, _| Box::new(SendsAlone(Arc::clone(rig.log))));
    assert_eq!(rig.image.form().block_bytes(), 0, "a form without blocks");
    hold_the_card(&rig._device, true);
    for region in 0..rig._device.upload_ring().regions() {
        assert_eq!(rig.image(), SENT, "region {region}");
    }
    for lost in 1..=2 {
        // A point of service opens nothing the card still reads.
        assert_eq!(rig.image(), ["head"], "nothing recorded, nothing shown");
        let counted = rig.image.counts.images_lost.load(Ordering::Relaxed);
        assert_eq!(counted, lost);
    }
    hold_the_card(&rig._device, false);
    assert_eq!(rig.image_unserved(), SENT, "the next image goes");
    assert_eq!(rig.image.counts.images_lost.load(Ordering::Relaxed), 2);
}

/// The bytes of a region of the upload ring of the reference device at its opening.
fn opening_region_bytes() -> u64 {
    reference().1.upload_ring().region_bytes()
}

/// The bytes of an upload no region of the ring holds at its opening: twice a region.
fn past_a_region() -> usize {
    usize::try_from(opening_region_bytes() * 2).unwrap_or(usize::MAX)
}

/// One point of service of `device`.
#[track_caller]
fn serve(device: &GpuDevice) {
    service_point(device).unwrap_or_else(|error| panic!("a service point: {error}"));
}

/// Plays [`GROWING_IMAGES`] images of `rig`, a service point of the device after each, as the
/// module has them, and whether each said `word`.
fn images_that_say(rig: &mut Rig, word: &str) -> Vec<bool> {
    (0..GROWING_IMAGES)
        .map(|_| {
            let said = rig.image().contains(&word);
            assert!(rig.owner.asked(), "an image lost asks the service too");
            serve(&rig._device);
            said
        })
        .collect()
}

/// Plays `rig`, whose images ask more than a region holds: the first image is refused, the ring
/// grows once, and from then on every image says `word`.
fn grows_once(rig: &mut Rig, word: &str) {
    let set = rig._device.upload_ring().region_bytes();
    assert!(rig._device.upload_ring().regions() > 1, "images in flight");
    let said = images_that_say(rig, word);
    assert_eq!((said.first(), said.last()), (Some(&false), Some(&true)));
    assert!(said.is_sorted(), "once taken, always taken: {said:?}");
    let ring = rig._device.upload_ring();
    assert!(ring.region_bytes() > set);
    assert_eq!(ring.switched(), 1, "one change of the ring for one demand");
    assert_eq!(ring.switch_refused(), 0);
}

/// A graph with image blocks keeps every free region of the ring open for its next images; an
/// upload a region refused grows the ring all the same, once, and passes after, whether its pass
/// goes on without it or fails, its image lost after the recording. Faults seen failing: a region
/// open and unused holds the change, the upload refused at every image; the region of the image lost
/// kept as taken, every region held in turn.
#[test]
fn an_upload_refused_grows_the_ring_under_a_graph_with_blocks() {
    let bytes = past_a_region();
    for (fails, word) in [(false, "sent"), (true, "notice")] {
        let mut rig = Rig::of(64, |rig, block| {
            Box::new(Sends {
                log: Arc::clone(rig.log),
                block,
                bytes,
                fails,
            })
        });
        grows_once(&mut rig, word);
    }
}

/// A pass that uploads `bytes` in the region of its image, reads no image block, and asks the point
/// of service nothing itself.
struct AsksRoom {
    bytes: Arc<AtomicUsize>,
    /// Whether an upload refused fails the pass, and loses its image.
    fails: bool,
}

impl PassRecord for AsksRoom {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let bytes = self.bytes.load(Ordering::Relaxed);
        match ctx.recorder().upload(bytes, &mut |_| {}) {
            Err(error) if self.fails => Err(RecordFault { code: error.code() }),
            _ => Ok(()),
        }
    }
}

/// A pass the upload ring has no room for is not at fault while the ring is to grow, however long: a
/// load in the background holds its buffer here, over more images than a form may lose. The point of
/// service that grows it is asked, whether the pass fails or goes on without its bytes. The ring
/// grown, the image leaves. Fault seen failing: every refusal of the ring blamed, the form given up
/// on a slow machine (request 381).
#[test]
fn a_pass_that_waits_for_a_larger_ring_blames_no_form() {
    let bytes = past_a_region();
    for fails in [true, false] {
        let bytes = Arc::new(AtomicUsize::new(bytes));
        let mut rig = Rig::of(0, |_, _| Box::new(AsksRoom { bytes, fails }));
        let device = Arc::clone(&rig._device);
        serve(&device);
        let held = device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a background region: {error}"));
        for image in 0..GROWING_IMAGES {
            assert_eq!(rig.image().contains(&"notice"), !fails, "image {image}");
            assert!(rig.owner.asked(), "the ring grows at a point of service");
            let outcome = &rig.outcome;
            if fails {
                assert_eq!(outcome.last().lost, Some(ImageLoss::NoReserve));
            }
            let blamed = (outcome.lost_images(), outcome.gives_up());
            assert_eq!(blamed, (0, false), "image {image}");
            serve(&device);
        }
        assert_eq!(device.upload_ring().switched(), 0, "held all along");
        drop(held);
        for _ in 0..GROWING_IMAGES {
            serve(&device);
            let _ = rig.image();
        }
        assert_eq!(device.upload_ring().switched(), 1);
        assert!(rig.image().contains(&"notice"), "the image leaves");
    }
}

/// A pass the ring cannot grow for is at fault once a service point looked, its first image never;
/// and a look of long ago accuses no one: the memory given back since, the images that ask again wait
/// for the next look, however late it comes. Fault seen failing: the last look kept for ever, the
/// form of a second heavy load given up before any service point (request 381).
#[test]
fn only_a_look_since_the_first_refusal_blames_the_form() {
    let past = past_a_region();
    let asked = Arc::new(AtomicUsize::new(past));
    let mut rig = Rig::of(0, |_, _| {
        Box::new(AsksRoom {
            bytes: Arc::clone(&asked),
            fails: true,
        })
    });
    let device = Arc::clone(&rig._device);
    let open = t3dd_gpu::GpuMemorySettings::default();
    device.set_memory_settings(&t3dd_gpu::GpuMemorySettings {
        warning_permille: 0,
        critical_permille: 0,
        ..open.clone()
    });
    let mut losses = Vec::new();
    for _ in 0..=LOST_IMAGES {
        let _ = rig.image();
        losses.push(rig.outcome.last().lost);
        serve(&device);
    }
    assert_eq!(losses[0], Some(ImageLoss::NoReserve), "no one looked yet");
    assert!(
        losses[1..]
            .iter()
            .all(|lost| *lost == Some(ImageLoss::PassFault)),
        "{losses:?}"
    );
    assert!(rig.outcome.gives_up(), "the budget holds the ring");
    device.set_memory_settings(&open);
    asked.store(0, Ordering::Relaxed);
    assert!(rig.image().contains(&"notice"), "a light image leaves");
    asked.store(past, Ordering::Relaxed);
    for image in 0..=LOST_IMAGES {
        let _ = rig.image();
        assert_eq!(
            (rig.outcome.last().lost, rig.outcome.lost_images()),
            (Some(ImageLoss::NoReserve), 0),
            "image {image}"
        );
    }
}

/// A pass that uploads as many bytes, when there are some, then pushes as many blocks of data.
struct FillsThenPushes(usize, u32);

impl PassRecord for FillsThenPushes {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let recorder = ctx.recorder();
        if self.0 > 0 {
            let sent = recorder.upload(self.0, &mut |_| {});
            assert!(sent.is_ok(), "the region holds them: {sent:?}");
        }
        for _ in 0..self.1 {
            recorder
                .push_data(&[0; 16])
                .map_err(|error| RecordFault { code: error.code() })?;
        }
        Ok(())
    }
}

/// Pushed data are taken from the ring at the encoding: an image whose uploads left them no room is
/// lost before it leaves, blames nothing, and the ring grows for them. Fault seen failing: the
/// image submitted, its commands skipped, shown without them, and its form at fault (request 381).
#[test]
fn an_image_without_room_for_its_pushed_data_never_leaves() {
    let bytes = usize::try_from(opening_region_bytes()).unwrap_or(usize::MAX);
    waits_for_its_pushed_data(Rig::of(0, |_, _| Box::new(FillsThenPushes(bytes, 1))));
}

/// The same when the pushed data of two passes fit one without the other: the ring grows for both.
/// Fault seen failing: the data of the pass refused counted alone, which a region of the same size
/// holds, the ring said as large as it may be and the form given up.
#[test]
fn the_ring_grows_for_the_pushed_data_of_every_pass() {
    let step = reference()
        .1
        .capabilities()
        .profile()
        .limits
        .upload_align_bytes;
    // Three blocks are left, two passes push two each.
    let bytes = opening_region_bytes() - 3 * u64::from(step);
    let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
    let over = Box::new(FillsThenPushes(0, 2));
    waits_for_its_pushed_data(Rig::followed_by(Some(over), 0, |_, _| {
        Box::new(FillsThenPushes(bytes, 2))
    }));
}

/// The images of `rig` wait for the room of their pushed data, then leave, their form never blamed.
#[track_caller]
fn waits_for_its_pushed_data(mut rig: Rig) {
    assert_eq!(rig.image(), ["head"], "nothing leaves");
    assert_eq!(rig.outcome.last().lost, Some(ImageLoss::NoReserve));
    assert_eq!(rig.outcome.lost_images(), 0);
    assert!(rig.owner.asked(), "the ring grows at a point of service");
    for _ in 0..GROWING_IMAGES {
        serve(&rig._device);
        let _ = rig.image();
        assert_eq!(rig.outcome.lost_images(), 0);
    }
    assert_eq!(rig._device.upload_ring().switched(), 1);
    assert!(rig.image().contains(&"notice"), "the image leaves");
    assert_eq!(rig.outcome.last().lost, None);
}

/// A pass that says the upload ring full, which refused nothing to its image, is at fault as for any
/// other code. Fault seen failing: the code alone excused, a pass wrong for ever never given up.
#[test]
fn a_ring_said_full_that_refused_nothing_blames_the_form() {
    let faults = (vec![Some(ImageLoss::PassFault); 3], 3);
    assert_eq!(losses_of(t3dd_gpu::codes::UPLOAD_FULL, false), faults);
}

/// The image blocks themselves larger than a region: the image is lost before it records, its
/// region given back, and the ring grows for it. Fault seen failing: the region of the image lost
/// kept as written, never sealed, its refusal never read.
#[test]
fn image_blocks_larger_than_a_region_grow_the_ring() {
    let bytes = u32::try_from(opening_region_bytes() * 2).unwrap_or(u32::MAX);
    let mut rig = Rig::of(bytes, |rig, _| Clear::of(rig.log));
    grows_once(&mut rig, "notice");
}

/// A clear of the output that notes the address it was given of the image block `block`.
struct Addressed {
    block: ImageBlockId,
    seen: Arc<Mutex<Option<ImageBlockAddress>>>,
}

impl PassRecord for Addressed {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        *self.seen.locked() = ctx.image_block(self.block);
        Ok(())
    }
}

/// An output of `device` whose one pass notes the address of its block of the image, the second
/// block of the slice, and where it notes it.
fn addressed_image(
    device: &Arc<GpuDevice>,
) -> (Arc<OutputImage>, Arc<Mutex<Option<ImageBlockAddress>>>) {
    let (mut builder, out, objects, _) = versioned_window(device);
    builder.image_block(name_key("placements"), 48);
    let camera = builder.image_block(name_key("camera"), 64);
    let seen = Arc::default();
    let mut pass = builder.pass(name_key("reads"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Addressed {
        block: camera,
        seen: Arc::clone(&seen),
    }));
    let image = output_image(
        device,
        declared(builder),
        core::slice::from_ref(&objects),
        Arc::default(),
        CutsMode::Precise,
    );
    (image, seen)
}

/// A pass is given, with the address the lock rewrites, where a shader reads its block (G-R3.2):
/// the same as the owner of the lock reads, the offset counted from the region of the image. Fault
/// seen failing: the offset of the block left out of the span of the slice.
#[test]
fn a_pass_is_given_where_a_shader_reads_its_block() {
    let (_scheduler, device) = reference();
    let (image, seen) = addressed_image(&device);
    let slot = image
        .block_slot(name_key("camera"))
        .unwrap_or_else(|| panic!("the camera has a slot"));
    // Two images, two regions of the ring: the offset is that of the region.
    for _ in 0..2 {
        let _ = play(&image, &device, false);
        let given = seen
            .locked()
            .take()
            .unwrap_or_else(|| panic!("the pass was given its address"));
        assert_eq!(given, image.block_address(slot));
        let region = u64::from(given.region) * device.upload_ring().region_bytes();
        assert_eq!(region + u64::from(given.shader.offset), given.offset);
    }
}

/// An image whose blocks no shader reads yet, no service point having written the views of the
/// upload ring, is lost, never recorded on an index of nothing; from the first service point on, the
/// next image goes (G-R3.6). Fault seen failing: the refusal of the card left out, the image recorded.
#[test]
fn an_image_whose_blocks_no_shader_reads_yet_is_lost() {
    let (_scheduler, device) = unserved_with(&t3dd_gpu::DeviceOptions::default());
    let (image, seen) = addressed_image(&device);
    open_upload_regions(&device);
    assert_ne!(image.plan(None), ExclusiveOutcome::Continue);
    assert!(seen.locked().is_none(), "nothing recorded");
    serve(&device);
    let _ = play(&image, &device, false);
    assert!(seen.locked().is_some(), "the next image goes");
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
    let api = device.capabilities().profile().column;
    let outcome = OutputOutcome::new(LOST_IMAGES);
    let input = CompileInput {
        order: OrderMode::Memory,
        cuts,
        capacity: [SIDE, SIDE],
        images_in_flight: 1,
        max_units,
        ..small_input(api)
    };
    image_under(device, set, objects, claims, &input, outcome)
}

/// An output image of `set` on `device`, its resources bound to `objects` by rank, its cases
/// claimed through `claims`, compiled under `input`, its images ending in `outcome`.
fn image_under(
    device: &Arc<GpuDevice>,
    set: crate::declare::PassSet,
    objects: &[Vec<CardObject>],
    claims: Arc<AtomicU64>,
    input: &CompileInput,
    outcome: OutputOutcome,
) -> Arc<OutputImage> {
    image_of_sets(device, &[set], objects, claims, input, outcome)
}

/// `image_under`, of several contributions.
fn image_of_sets(
    device: &Arc<GpuDevice>,
    sets: &[crate::declare::PassSet],
    objects: &[Vec<CardObject>],
    claims: Arc<AtomicU64>,
    input: &CompileInput,
    outcome: OutputOutcome,
) -> Arc<OutputImage> {
    let form = compile(sets, input, &Flat).unwrap_or_else(|error| panic!("compiled: {error}"));
    let bound = bind(&form, objects).unwrap_or_else(|error| panic!("bound: {error}"));
    image_bound(device, 1, (form, bound), claims, outcome)
}

/// The output image number `number` of the form `form`, bound as `bound`.
fn image_bound(
    device: &Arc<GpuDevice>,
    number: u64,
    (form, bound): (crate::compile::CompiledRenderGraph, crate::bind::BoundForm),
    claims: Arc<AtomicU64>,
    outcome: OutputOutcome,
) -> Arc<OutputImage> {
    let access = device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate: {error}"));
    let tapes = ImageTapesSlot::reporting(&access, form.kept_places(), outcome.tapes())
        .unwrap_or_else(|error| panic!("the case of the tapes: {error}"));
    OutputImage::new(OutputImageParts {
        number,
        outcome,
        form,
        bound,
        access,
        slot: tapes,
        claims,
        extent: OutputExtent::new([SIDE, SIDE], Arc::default()),
        images_in_flight: 1,
        neutral: NEUTRAL,
        neutral_filled: Arc::new(AtomicBool::new(true)),
        switches: SWITCHES,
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
    let (mut builder, out, objects, _) = versioned_window(device);
    let block = builder.image_block(name_key("camera"), 64);
    let mut pass = builder.pass(name_key("long"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.splittable(items);
    pass.record(Box::new(FirstReads { block }));
    let set = declared(builder);
    (set, vec![objects])
}

/// One image of `image` played node by node on the thread of the test: the plan, each unit
/// recorded in order, the gathering; the tapes of the units given back to the caller first when
/// `take` is set.
pub(crate) fn play(
    image: &OutputImage,
    device: &GpuDevice,
    take: bool,
) -> Vec<t3dd_gpu::CommandTape> {
    play_as(image, None, device, take)
}

/// [`play`], the image `numbered` by a conductor.
pub(crate) fn play_as(
    image: &OutputImage,
    numbered: Option<t3dd_gpu::NumberedImage>,
    device: &GpuDevice,
    take: bool,
) -> Vec<t3dd_gpu::CommandTape> {
    open_upload_regions(device);
    assert_eq!(image.plan(numbered), ExclusiveOutcome::Continue);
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
    // The nodes of the card, played by nobody: an image gathered left.
    if image.gather() == ExclusiveOutcome::Continue {
        image.played_out();
    }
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
    image.set_switches(WITHOUT_KEPT);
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
    let (mut builder, out, objects, _) = versioned_window(&device);
    // A block past what a region of the ring holds: the head of the image is refused.
    let too_large = u32::MAX / 2;
    builder.image_block(name_key("huge"), too_large);
    clear_pass(&mut builder, "clear", out, Clear::of(&Log::default()));
    let set = declared(builder);
    let claims = Arc::new(AtomicU64::new(0));
    let image = output_image(
        &device,
        set,
        &[objects],
        Arc::clone(&claims),
        CutsMode::Precise,
    );
    open_upload_regions(&device);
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
    let (mut builder, out, objects, _) = versioned_window(&device);
    // Passes that write no log: what the author does in `record` is its own (§6).
    clear_pass(&mut builder, "clear", out, Box::new(Quiet));
    let mut pass = builder.pass(name_key("glow"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.optional();
    pass.record(Box::new(Quiet));
    let set = declared(builder);
    let image = output_image(&device, set, &[objects], Arc::default(), CutsMode::Precise);
    assert!(image.switch_pass(name_key("glow"), true).is_ok());
    // Every pass records at each image: what is measured is the recording itself.
    image.set_switches(WITHOUT_KEPT);
    for _ in 0..4 {
        let _ = play(&image, &device, false);
    }
    let counted = allocations_of!(|| {
        for _ in 0..100 {
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            let facts = image.facts();
            for block in 0..image.unit_count() {
                image.record(block, Some(&device), facts);
            }
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
        }
    });
    assert_eq!(counted, 0, "the nodes of an image allocate nothing");
}

/// A contribution and its window imported of a version: the builder, the window, its object and
/// its cell.
fn versioned_window(
    device: &GpuDevice,
) -> (
    PassSetBuilder,
    crate::declare::DeclaredTexture,
    Vec<CardObject>,
    VersionCell,
) {
    let (texture, index) = target(device);
    let version = VersionCell::new();
    let (builder, out) = fixed_window(texture, version.clone());
    (
        builder,
        out,
        vec![CardObject::Texture { texture, index }],
        version,
    )
}

/// A pass that faults while `fault` is set.
pub(crate) struct Faults {
    pub(crate) fault: Arc<core::sync::atomic::AtomicBool>,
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
    let (mut builder, out, objects, _) = versioned_window(device);
    let fault = Arc::new(core::sync::atomic::AtomicBool::new(false));
    clear_pass(
        &mut builder,
        "clear",
        out,
        Box::new(Faults {
            fault: Arc::clone(&fault),
        }),
    );
    let set = declared(builder);
    let image = output_image(device, set, &[objects], Arc::default(), CutsMode::Precise);
    image.set_switches(WITHOUT_KEPT);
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
        *self.given.locked() = given;
        Ok(())
    }
}

/// A buffer of the reference device and its view.
fn buffer(device: &GpuDevice) -> CardObject {
    let account = test_account();
    let name = test_name("render_graph.tests.buffer");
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
    let (mut builder, window, mut objects, window_version) = versioned_window(&device);
    let data_version = VersionCell::new();
    let data_object = buffer(&device);
    let data_buffer = match data_object {
        CardObject::Buffer { buffer, .. } => buffer,
        CardObject::Texture { .. } | CardObject::Current { .. } => panic!("a buffer"),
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
    clear_pass(&mut builder, "paint", window, Clear::of(&Log::default()));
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
    copy_pass(
        &mut builder,
        "grab",
        window,
        shown,
        Clear::of(&Log::default()),
    );
    let set = declared(builder);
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
    let seen = || *given.locked();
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
    open_upload_regions(&device);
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
    open_upload_regions(&device);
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

/// `a_pass_at_fault_says_its_name_and_its_code`: what stops the recording of a pass reaches the
/// point of service with the name of the pass: the code its recording gave, then the refusal of the
/// card, whose reservoir of chunks is taken whole. Noted once per point of service, every fault
/// counted; nothing when nothing fails. Fault seen failing: the refusal of the recorder swallowed,
/// the pass only missing.
#[test]
fn a_pass_at_fault_says_its_name_and_its_code() {
    let (_scheduler, device) = reference();
    let (image, fault) = faulting_clear(&device);
    let _ = play(&image, &device, false);
    assert_eq!(image.notes().take_fault(), None, "nothing failed");
    fault.store(true, Ordering::Relaxed);
    for _ in 0..2 {
        let _ = play(&image, &device, false);
    }
    let at_fault = |code| {
        Some(crate::nodes::PassFault {
            pass: name_key("clear"),
            code,
        })
    };
    assert_eq!(
        image.notes().take_fault(),
        at_fault(crate::codes::UNKNOWN_RESOURCE)
    );
    assert_eq!(image.notes().take_fault(), None, "once");
    fault.store(false, Ordering::Relaxed);
    let mut held = Vec::new();
    while device.tape_chunks().free > 0 {
        let header = t3dd_gpu::PassHeader::main(0, t3dd_gpu::PassRegion::without());
        held.push(
            device
                .begin_copy(&header)
                .unwrap_or_else(|error| panic!("a recorder: {error}")),
        );
    }
    let _ = play(&image, &device, false);
    drop(held);
    assert_eq!(
        image.notes().take_fault(),
        at_fault(t3dd_gpu::codes::TAPE_FULL)
    );
    assert_eq!(image.counts.faults.load(Ordering::Relaxed), 3);
}

/// `a_list_of_tapes_full_is_a_fault_of_its_pass`: a pass whose tapes are more than the list of an
/// image holds (`gpu.tape.tapes_per_image`) is at fault by `gpu.tape_full`, and its image is lost.
/// Fault seen failing: the tapes past the list let go, the image submitted without them.
#[test]
fn a_list_of_tapes_full_is_a_fault_of_its_pass() {
    /// Fixed (test): the fewest tapes of an image the settings take.
    const PLACE: u32 = 16;
    let mut options = t3dd_gpu::DeviceOptions::default();
    options.tapes.tape.tapes_per_image = PLACE;
    options.tapes.tape.max_growth_factor = 1;
    let (_scheduler, device) = reference_with(&options);
    let (set, objects) = long_pass(&device, 4_096);
    let claims = Arc::default();
    let image = output_image_of(&device, set, &objects, claims, CutsMode::Coarse, PLACE * 2);
    image.set_switches(WITHOUT_KEPT);
    let _ = play(&image, &device, false);
    assert_eq!(image.notes().take_fault(), None, "in one unit");
    let _ = play(&image, &device, false);
    assert!(image.unit_count() > PLACE, "{} units", image.unit_count());
    assert_eq!(
        image.notes().take_fault(),
        Some(crate::nodes::PassFault {
            pass: name_key("long"),
            code: t3dd_gpu::codes::TAPE_FULL,
        })
    );
    assert_eq!(image.counts.images_lost.load(Ordering::Relaxed), 1);
}

/// A kept tape the plan took back and the gathering no longer finds puts its pass at fault by
/// `render_graph.kept_tape_missing`; the next image records it again. Fault seen failing: the pass
/// lost without its name nor a code.
#[test]
fn a_kept_tape_missing_says_its_pass() {
    let (_scheduler, device) = reference();
    let (image, _) = faulting_clear(&device);
    image.set_switches(SWITCHES);
    // Kept by the first image, its list given back by the second.
    for _ in 0..2 {
        let _ = play(&image, &device, false);
    }
    open_upload_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    assert_eq!(image.unit_count(), 0, "its tape is taken back");
    image.lose_taken_back();
    assert_eq!(image.gather(), ExclusiveOutcome::EndRun);
    assert_eq!(
        image.notes().take_fault(),
        Some(crate::nodes::PassFault {
            pass: name_key("clear"),
            code: crate::codes::KEPT_TAPE_MISSING,
        })
    );
    let _ = play(&image, &device, false);
    assert_eq!(image.unit_count(), 1, "recorded again");
    assert_eq!(image.notes().take_fault(), None);
}

/// A copy from the upload ring, stamped all the same.
struct NamesRing(t3dd_gpu::BufferId);

impl PassRecord for NamesRing {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        ctx.recorder().copy_buffer(&t3dd_gpu::BufferCopy {
            from: t3dd_gpu::BufferRange {
                buffer: t3dd_gpu::BufferRef::Upload,
                offset: 0,
                bytes: 16,
            },
            to: self.0,
            to_offset: 0,
        });
        Ok(())
    }
}

/// A tape the card refuses to keep puts its pass at fault by the code of the refusal, counted.
/// Fault seen failing: the refusal counted alone, the pass lost without its name nor a code.
#[test]
fn a_tape_refused_to_be_kept_says_its_pass() {
    let (_scheduler, device) = reference();
    let (mut builder, out, objects, _) = versioned_window(&device);
    let (from, index) = target(&device);
    let source = builder.import_texture(
        name_key("source"),
        ImportedTexture::Fixed {
            texture: from,
            version: VersionCell::new(),
        },
        Use::Sampled(ReadStage::Fragment),
        Use::Sampled(ReadStage::Fragment),
    );
    let CardObject::Buffer { buffer, .. } = buffer(&device) else {
        panic!("a buffer");
    };
    copy_pass(
        &mut builder,
        "send",
        source,
        out,
        Box::new(NamesRing(buffer)),
    );
    let source = vec![CardObject::Texture {
        texture: from,
        index,
    }];
    let objects = [objects, source];
    let set = declared(builder);
    let image = output_image(&device, set, &objects, Arc::default(), CutsMode::Precise);
    let _ = play(&image, &device, false);
    assert_eq!(
        image.notes().take_fault(),
        Some(crate::nodes::PassFault {
            pass: name_key("send"),
            code: t3dd_gpu::codes::KEPT_TAPE_NAMES_UPLOAD_RING,
        })
    );
    assert_eq!(image.counts.keep_refused.load(Ordering::Relaxed), 1);
    assert_eq!(image.counts.faults.load(Ordering::Relaxed), 1);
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
        let (mut builder, out, objects, _) = versioned_window(&device);
        let mut pass = builder.pass(name_key("long"));
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.splittable(64);
        pass.record(Box::new(Ranges(Arc::clone(&ranges))));
        let set = declared(builder);
        let image = output_image_of(
            &device,
            set,
            core::slice::from_ref(&objects),
            Arc::default(),
            CutsMode::Precise,
            participants,
        );
        image.set_switches(WITHOUT_KEPT);
        let _ = play(&image, &device, false);
        if let Ok(mut ranges) = ranges.lock() {
            ranges.clear();
        }
        // The units recorded last first, as workers may take them.
        open_upload_regions(&device);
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
    let (mut builder, out, objects, _) = versioned_window(&device);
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
    let set = declared(builder);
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
    open_upload_regions(&device);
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
    let (mut builder, out, objects, _) = versioned_window(&device);
    let camera = builder.image_block(name_key("camera"), 64);
    clear_pass(&mut builder, "clear", out, Box::new(Quiet));
    let mut pass = builder.pass(name_key("camera"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.record(Box::new(FirstReads { block: camera }));
    let set = declared(builder);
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
        open_upload_regions(&device);
        let counted = allocations_of!(|| {
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            let facts = image.facts();
            for block in 0..image.unit_count() {
                image.record(block, Some(&device), facts);
            }
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
            image.played_out();
        });
        total += counted;
    }
    assert!(
        image.counts.kept.load(Ordering::Relaxed) > 0,
        "the clear taken back"
    );
    assert_eq!(total, 0, "the nodes of an image allocate nothing");
}

/// The place of a current import, as a form is bound before any image.
const CURRENT: CardObject = CardObject::Current {
    blank: NEUTRAL.texture,
    index: NEUTRAL.texture_index,
};

/// The image of `window` on `device`, compiled for `api`, its images ending in `outcome`.
fn shown_image(
    device: &Arc<GpuDevice>,
    window: &ShownWindow,
    api: ApiFamily,
    outcome: OutputOutcome,
) -> Arc<OutputImage> {
    image_under(
        device,
        window.contribution(),
        &[vec![CURRENT], vec![CURRENT]],
        Arc::default(),
        &small_input(api),
        outcome,
    )
}

/// A target of the reference device, as its owner publishes it.
fn published(device: &GpuDevice) -> crate::current::CurrentTexture {
    crate::current::CurrentTexture {
        texture: target(device).0,
        extent: [SIDE, SIDE],
        format: TextureFormat::Rgba8Unorm,
    }
}

/// Every unit of the image of `image` recorded on `device`.
fn record_all(image: &OutputImage, device: &GpuDevice) {
    let facts = image.facts();
    for block in 0..image.unit_count() {
        image.record(block, Some(device), facts);
    }
}

/// `a_current_texture_that_changes_allocates_nothing`: another texture shown at each image, the
/// plan, the recording on a thread of its own and the gathering allocate nothing on their thread;
/// each image copies the texture published before it. Fault seen failing: the lists of a unit
/// made again at each image.
#[test]
fn a_current_texture_that_changes_allocates_nothing() {
    let (_scheduler, device) = reference();
    let window = ShownWindow::new();
    window.output.publish(Some(published(&device)));
    let shown: Vec<_> = (0..4).map(|_| published(&device)).collect();
    window.shown.publish(Some(shown[0]));
    let api = device.capabilities().profile().column;
    let image = shown_image(&device, &window, api, OutputOutcome::new(LOST_IMAGES));
    // Warm: the lists of the card, the kept tape of each image given back.
    for texture in &shown {
        window.shown.publish(Some(*texture));
        let _ = play(&image, &device, false);
    }
    let mut counted = [0; 3];
    for texture in shown.iter().cycle().take(100) {
        open_upload_regions(&device);
        counted[0] += allocations_of!(|| {
            window.shown.publish(Some(*texture));
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
        });
        counted[1] += std::thread::scope(|scope| {
            scope
                .spawn(|| allocations_of!(|| record_all(&image, &device)))
                .join()
                .unwrap_or_else(|_| panic!("recorded"))
        });
        counted[2] += allocations_of!(|| {
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
            image.played_out();
        });
        let seen = window.seen.locked().map(|[from, _]| from);
        assert_eq!(seen, Some(*texture), "the texture of this image");
    }
    assert_eq!(counted, [0; 3], "the plan, the recording, the gathering");
}

/// The layout the output `output` leaves at the entry of the copy recorded at this image.
fn leaves(image: &OutputImage, output: TextureId) -> Vec<(t3dd_gpu::Layout, t3dd_gpu::Layout)> {
    layouts_of(image, 0, output)
}

/// The changes of layout of `output` the tape of the unit `unit` of this image poses.
fn layouts_of(
    image: &OutputImage,
    unit: u32,
    output: TextureId,
) -> Vec<(t3dd_gpu::Layout, t3dd_gpu::Layout)> {
    layouts_in(image.tape_cuts(unit), output)
}

/// The changes of layout of `output` among `cuts`.
fn layouts_in(
    cuts: Vec<t3dd_gpu::SyncCut>,
    output: TextureId,
) -> Vec<(t3dd_gpu::Layout, t3dd_gpu::Layout)> {
    cuts.into_iter()
        .filter_map(|cut| match cut {
            t3dd_gpu::SyncCut::Layout {
                texture, from, to, ..
            } if texture == output => Some((from, to)),
            _ => None,
        })
        .collect()
}

/// `the_output_enters_its_first_image_without_content`: under an API of layouts, the first image
/// of a texture just made leaves from an undefined layout, the next one from the source of a
/// copy its import declares; its tape, which carries the first change, is not kept; an image lost
/// leaves the first entry to the next; another form of the output takes it from there. Fault
/// seen failing: the first entry never followed, the first image leaving from a layout the
/// texture never had.
#[test]
fn the_output_enters_its_first_image_without_content() {
    use t3dd_gpu::Layout::{CopyDestination, CopySource, Undefined};
    let (_scheduler, device) = reference();
    let window = ShownWindow::new();
    let output = published(&device);
    window.output.publish(Some(output));
    window.shown.publish(Some(published(&device)));
    let outcome = OutputOutcome::new(LOST_IMAGES);
    let image = shown_image(&device, &window, ApiFamily::Vulkan, outcome.clone());
    // Recorded at each image: what its tape holds is what is read.
    image.set_switches(WITHOUT_KEPT);
    let entry = |image: &OutputImage, left: bool| {
        // The same texture given again: its copy runs at each image.
        window.shown.publish(window.shown.read());
        open_upload_regions(&device);
        assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
        record_all(image, &device);
        let cuts = leaves(image, output.texture);
        assert_eq!(image.gather(), ExclusiveOutcome::Continue);
        if left {
            image.played_out();
        }
        cuts
    };
    let first = [(Undefined, CopyDestination), (CopyDestination, CopySource)];
    let next = [(CopySource, CopyDestination), (CopyDestination, CopySource)];
    assert_eq!(entry(&image, false), first);
    assert_eq!(entry(&image, true), first, "the image before never left");
    // Another form of the output, its cell the same.
    let second = shown_image(&device, &window, ApiFamily::Vulkan, outcome);
    second.set_switches(WITHOUT_KEPT);
    assert_eq!(entry(&second, true), next);
    assert_eq!(entry(&second, true), next);
}

/// `a_texture_exported_is_laid_out_until_an_image_ran` (R1.55): under an API of layouts, the head of
/// the first image lays the texture made with the form out, from a content undefined to its use
/// outside; an image lost leaves it to the next; once an image ran, no head is recorded. Fault to be
/// seen: the first layouts taken as posed by an image the card never ran.
#[test]
fn a_texture_exported_is_laid_out_until_an_image_ran() {
    let (_scheduler, device) = reference();
    let exported = Exported::on(&device);
    assert_eq!(exported.head(&exported.image, None), LAID_OUT);
    let before = "the image before never left";
    assert_eq!(exported.head(&exported.image, LEFT), LAID_OUT, "{before}");
    assert_eq!(
        exported.head(&exported.image, LEFT),
        Vec::new(),
        "laid out once"
    );
}

/// `an_image_made_again_keeps_what_its_textures_hold` (R1.55): the image made again of a form, on the
/// same textures (a code deposited, a ring of times of another size, a form taken back), lays them out
/// only when no image did: from a content undefined, it would throw away what they hold. Fault seen
/// failing: the first layouts posed again by each image made.
#[test]
fn an_image_made_again_keeps_what_its_textures_hold() {
    let (_scheduler, device) = reference();
    for (end, due) in [(LEFT, Vec::new()), (None, LAID_OUT.to_vec())] {
        let exported = Exported::on(&device);
        assert_eq!(exported.head(&exported.image, end), LAID_OUT);
        let again = image_bound(
            &device,
            2,
            (
                exported.image.form().clone(),
                exported.image.bound().clone(),
            ),
            Arc::clone(&exported.claims),
            exported.outcome.clone(),
        );
        assert_eq!(exported.head(&again, LEFT), due, "{end:?}");
        assert_eq!(exported.head(&again, LEFT), Vec::new(), "{end:?}");
    }
}

/// `an_image_short_of_a_draw_laid_its_textures_out` (R1.55): an image that lacks a command, its
/// resource not resident yet, ran for the rest: its head posed the first layouts, and the next image
/// keeps what it wrote; one the card refused whole posed nothing. Fault seen failing: the layouts posed
/// again until an image lacks nothing.
#[test]
fn an_image_short_of_a_draw_laid_its_textures_out() {
    let (_scheduler, device) = reference();
    let exported = Exported::on(&device);
    let short_of = |short| exported.head(&exported.image, Some(Some(short)));
    assert_eq!(short_of(t3dd_gpu::ImageShortfall::Refused), LAID_OUT);
    let refused = "the image before was refused";
    assert_eq!(
        short_of(t3dd_gpu::ImageShortfall::NotResidentYet),
        LAID_OUT,
        "{refused}"
    );
    assert_eq!(exported.head(&exported.image, LEFT), Vec::new(), "it ran");
}

/// The first layout of a texture exported to a shader.
const LAID_OUT: [(t3dd_gpu::Layout, t3dd_gpu::Layout); 1] =
    [(t3dd_gpu::Layout::Undefined, t3dd_gpu::Layout::ShaderRead)];

/// How an image that left whole ended; `None` for one that never left, else what the card lacked.
const LEFT: Option<Option<t3dd_gpu::ImageShortfall>> = Some(None);

/// An output image, under an API of layouts, whose one pass clears a texture it exports.
struct Exported {
    device: Arc<GpuDevice>,
    image: Arc<OutputImage>,
    claims: Arc<AtomicU64>,
    outcome: OutputOutcome,
    texture: TextureId,
}

impl Exported {
    fn on(device: &Arc<GpuDevice>) -> Self {
        let (texture, index) = target(device);
        let mut builder = PassSetBuilder::new(crate::declare::ContributionId(1), 0);
        let view = builder.texture(
            name_key("view"),
            &crate::test_kit::whole(TextureFormat::Rgba8Unorm),
        );
        builder
            .export_texture(view, Use::Sampled(ReadStage::Fragment))
            .unwrap_or_else(|error| panic!("the export: {error}"));
        clear_pass(&mut builder, "draw", view, Clear::of(&Log::default()));
        let claims = Arc::default();
        let outcome = OutputOutcome::new(LOST_IMAGES);
        let image = image_under(
            device,
            declared(builder),
            &[vec![CardObject::Texture { texture, index }]],
            Arc::clone(&claims),
            &small_input(ApiFamily::Vulkan),
            outcome.clone(),
        );
        Self {
            device: Arc::clone(device),
            image,
            claims,
            outcome,
            texture,
        }
    }

    /// The layouts of the texture the head of the next image of `image` poses; that image ends as
    /// `end` says.
    fn head(
        &self,
        image: &Arc<OutputImage>,
        end: Option<Option<t3dd_gpu::ImageShortfall>>,
    ) -> Vec<(t3dd_gpu::Layout, t3dd_gpu::Layout)> {
        open_upload_regions(&self.device);
        assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
        let cuts = image.head_cuts();
        record_all(image, &self.device);
        assert_eq!(image.gather(), ExclusiveOutcome::Continue);
        if let Some(short) = end {
            image.played_out();
            self.outcome.tapes().taken_back_for_tests(short);
        }
        layouts_in(cuts, self.texture)
    }
}

/// A pass that fails by the code it holds, which `blames` its form or not.
struct FailsBy {
    code: t3dd_base::ErrorCode,
    blames: bool,
}

impl PassRecord for FailsBy {
    fn blames(&self, _code: t3dd_base::ErrorCode) -> bool {
        self.blames
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Err(RecordFault { code: self.code })
    }
}

/// How the images of a clear of a current texture end, its pass failing as `fails`, `touched` or
/// another cell of the form published again during each: the loss of each, then the row of those
/// that blame the form.
fn losses_by(fails: FailsBy, touched: bool) -> (Vec<Option<ImageLoss>>, u32) {
    let outcome = OutputOutcome::new(LOST_IMAGES);
    let losses = losses_beside(fails, Box::new(Quiet), touched, &outcome, &[]);
    (losses, outcome.lost_images())
}

/// The same, `beside` recording the pass of the other cell, and how each image ends noted in `outcome`;
/// one that sends by parts says that it can send less at the images `less`.
fn losses_beside(
    fails: FailsBy,
    beside_record: Box<dyn PassRecord>,
    touched: bool,
    outcome: &OutputOutcome,
    less: &[u32],
) -> Vec<Option<ImageLoss>> {
    use crate::current::{FirstEntry, TextureCell};
    let (_scheduler, device) = reference();
    let mut builder = PassSetBuilder::new(crate::declare::ContributionId(1), 0);
    let cells = ["output", "other"].map(|name| {
        let cell = TextureCell::new(FirstEntry::AsDeclared);
        cell.publish(Some(published(&device)));
        let current = ImportedTexture::Current(cell.clone());
        let import =
            builder.import_texture(name_key(name), current, Use::CopySource, Use::CopySource);
        (cell, import)
    });
    let [(output, target), (other, beside)] = cells;
    clear_pass(&mut builder, "clear", target, Box::new(fails));
    clear_pass(&mut builder, "beside", beside, beside_record);
    let api = device.capabilities().profile().column;
    let image = image_under(
        &device,
        declared(builder),
        &[vec![CURRENT], vec![CURRENT]],
        Arc::default(),
        &small_input(api),
        outcome.clone(),
    );
    (0..3_u32)
        .map(|number| {
            open_upload_regions(&device);
            if less.contains(&number) {
                outcome.note_can_send_less();
            }
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            let replaced = if touched { &output } else { &other };
            replaced.publish(Some(published(&device)));
            record_all(&image, &device);
            assert_eq!(image.gather(), ExclusiveOutcome::EndRun);
            outcome.last().lost
        })
        .collect()
}

/// A pass that sends by parts what it has, and records nothing.
struct ByParts;

impl PassRecord for ByParts {
    fn blames(&self, code: t3dd_base::ErrorCode) -> bool {
        code != t3dd_gpu::codes::UPLOAD_FULL
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// A pass without room in a ring that can grow no more, in a form a pass of which sends by parts. One
/// proved, or without one before it, keeps its place: the images lost so are counted, the pass named.
/// One on trial with the one proved behind it gives its place back once the pass that sends by parts can
/// send no less, never before: a form right under a heavy load is not given up. It says so at each image.
/// Faults to see failing: the excuse of a form proved given to one on trial, which never gives its place
/// back, the window still for ever; the word of one image kept for the next ones.
#[test]
fn a_form_on_trial_gives_its_place_back_for_want_of_room() {
    const EVERY: &[u32] = &[0, 1, 2];
    const FIRST: &[u32] = &[0];
    for (form_before, by_parts, less, excused) in [
        (false, false, EVERY, 3),
        (false, false, &[], 3),
        (false, true, &[], 3),
        (true, false, EVERY, 3),
        (true, false, &[], 0),
        (true, true, EVERY, 3),
        (true, true, FIRST, 1),
        (true, true, &[], 0),
    ] {
        let case = (form_before, by_parts, less);
        let outcome = OutputOutcome::new(LOST_IMAGES);
        outcome.set_form_before(form_before);
        let fails = FailsBy {
            code: t3dd_gpu::codes::UPLOAD_FULL,
            blames: !by_parts,
        };
        let losses = losses_beside(fails, Box::new(ByParts), false, &outcome, less);
        let expected = (0..3_u32).map(|image| {
            Some(if image < excused {
                ImageLoss::NoReserve
            } else {
                ImageLoss::PassFault
            })
        });
        assert_eq!(losses, expected.collect::<Vec<_>>(), "{case:?}");
        assert_eq!(outcome.gives_up(), excused < 3, "{case:?}");
        assert_eq!(outcome.images_without_room(), excused, "{case:?}");
        let named = (excused > 0).then(|| name_key("clear"));
        assert_eq!(outcome.take_pass_without_room(), named, "{case:?}");
    }
}

/// The same, the pass written as most are: every fault of it blames its form.
fn losses_of(code: t3dd_base::ErrorCode, touched: bool) -> (Vec<Option<ImageLoss>>, u32) {
    losses_by(FailsBy { code, blames: true }, touched)
}

/// A pass that says a fault passing loses its images without a blame, however often. Fault to see
/// failing: the word of the pass not asked, a form that is right given up.
#[test]
fn a_fault_its_pass_says_passing_blames_no_form() {
    let fails = FailsBy {
        code: crate::codes::UNKNOWN_RESOURCE,
        blames: false,
    };
    let passing = (vec![Some(ImageLoss::Retaken); 3], 0);
    assert_eq!(losses_by(fails, false), passing);
}

/// A pass whose texture was replaced during the image, and which the card refuses for an object
/// gone, loses the image without a blame, however often. Fault seen failing: the publication
/// not compared at the loss, a window being resized rejecting a form that is right.
#[test]
fn a_texture_replaced_during_the_image_blames_no_form() {
    // Gone, or destroyed and waiting for the images that use it: the same to its owner.
    for code in [
        t3dd_gpu::codes::STALE_HANDLE,
        t3dd_gpu::codes::USE_AFTER_DESTROY,
    ] {
        let passing = (vec![Some(ImageLoss::Retaken); 3], 0);
        assert_eq!(losses_of(code, true), passing, "{code}");
    }
}

/// `a_publication_at_each_image_never_hides_a_fault`: a pass at fault blames its form though its
/// owner publishes a texture at every image; so does an object gone when the texture replaced is
/// one its pass does not touch. Fault seen failing: any fault taken for a replacement once a cell
/// has a newer publication, the form at fault tried without end.
#[test]
fn a_publication_at_each_image_never_hides_a_fault() {
    let blamed = (vec![Some(ImageLoss::PassFault); 3], 3);
    assert_eq!(losses_of(crate::codes::UNKNOWN_RESOURCE, true), blamed);
    assert_eq!(losses_of(t3dd_gpu::codes::STALE_HANDLE, false), blamed);
    assert_eq!(losses_of(t3dd_gpu::codes::USE_AFTER_DESTROY, false), blamed);
}

/// What an image lost after its plan skipped, kept or recorded proves nothing: the next image
/// records it. Fault seen failing: a copy that keeps its output skipped as unchanged after the
/// one image that recorded it never left, the window without its image.
#[test]
fn an_image_lost_is_recorded_again() {
    let (_scheduler, device) = reference();
    let window = ShownWindow::new();
    window.output.publish(Some(published(&device)));
    window.shown.publish(Some(published(&device)));
    let api = device.capabilities().profile().column;
    let image = shown_image(&device, &window, api, OutputOutcome::new(LOST_IMAGES));
    open_upload_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    record_all(&image, &device);
    // Gathered, and never taken back by the card.
    assert_eq!(image.gather(), ExclusiveOutcome::Continue);
    let _ = play(&image, &device, false);
    assert_eq!(window.recordings(), 2, "recorded again");
    let _ = play(&image, &device, false);
    assert_eq!(window.recordings(), 2, "unchanged once it left");
}

/// The notice reads whether the output holds its content: once its copy recorded, and while it
/// is skipped as unchanged; not when the copy is not due, nor for an import no pass writes. Fault
/// seen failing: the content read from the pass recorded alone, an unchanged window shown as
/// empty.
#[test]
fn an_import_holds_its_content_once_written_or_unchanged() {
    let (_scheduler, device) = reference();
    let window = ShownWindow::new();
    window.output.publish(Some(published(&device)));
    let api = device.capabilities().profile().column;
    let image = shown_image(&device, &window, api, OutputOutcome::new(LOST_IMAGES));
    let slot = |name: &str| {
        image
            .content_slot(name_key(name))
            .unwrap_or_else(|| panic!("the import {name}"))
    };
    let (output, shown) = (slot("output"), slot("shown"));
    assert_eq!(image.content_slot(name_key("none")), None);
    let _ = play(&image, &device, false);
    assert!(!image.holds_content(output), "nothing shown");
    window.shown.publish(Some(published(&device)));
    let _ = play(&image, &device, false);
    assert!(image.holds_content(output), "recorded");
    let _ = play(&image, &device, false);
    assert_eq!(window.recordings(), 1);
    assert!(image.holds_content(output), "unchanged");
    assert!(!image.holds_content(shown), "written by no pass");
    window.shown.publish(None);
    let _ = play(&image, &device, false);
    assert!(!image.holds_content(output), "withdrawn");
}

/// The contribution of a window of the tests, then one that lays the texture of `panel` over the
/// output of that window.
fn laid_over(window: &ShownWindow, panel: &ShownWindow) -> [crate::declare::PassSet; 2] {
    let mut builder = PassSetBuilder::new(crate::declare::ContributionId(2), 1);
    let from = builder.import_texture(
        name_key("panel"),
        ImportedTexture::Current(panel.shown.clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let to = builder.overlay_texture(name_key("under_panel"), &window.output, Use::CopySource);
    panel.declare(&mut builder, "lay", [from, to]);
    [window.contribution(), declared(builder)]
}

/// A pass laid over the output runs after the pass that draws it, on the layouts it left; it is
/// recorded again though the output did not change, and never says by itself that the output holds
/// an image. Fault seen failing: the output given back by the pass laid over alone, left a target of
/// copies while the panel is withdrawn.
#[test]
fn a_pass_laid_over_follows_the_writer_and_says_no_content() {
    use t3dd_gpu::Layout::{CopyDestination, CopySource, Undefined};
    let (_scheduler, device) = reference();
    let (window, panel) = (ShownWindow::new(), ShownWindow::new());
    let output = published(&device);
    window.output.publish(Some(output));
    panel.shown.publish(Some(published(&device)));
    let image = image_of_sets(
        &device,
        &laid_over(&window, &panel),
        &[vec![CURRENT], vec![CURRENT], vec![CURRENT], vec![CURRENT]],
        Arc::default(),
        &small_input(ApiFamily::Vulkan),
        OutputOutcome::new(LOST_IMAGES),
    );
    let slot = image
        .content_slot(name_key("output"))
        .unwrap_or_else(|| panic!("the output"));
    let _ = play(&image, &device, false);
    assert_eq!((window.recordings(), panel.recordings()), (0, 1));
    assert!(!image.holds_content(slot), "a panel alone is no image");

    let output = published(&device);
    window.output.publish(Some(output));
    window.shown.publish(Some(published(&device)));
    open_upload_regions(&device);
    assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
    record_all(&image, &device);
    let entered = |unit| layouts_of(&image, unit, output.texture);
    assert_eq!(
        entered(0),
        [(Undefined, CopyDestination), (CopyDestination, CopySource)],
        "the writer, right at an image without the pass laid over"
    );
    assert_eq!(
        entered(1).last(),
        Some(&(CopyDestination, CopySource)),
        "the pass laid over gives the output back"
    );
    assert!(entered(1).iter().all(|(from, _)| *from != Undefined));
    assert_eq!(image.gather(), ExclusiveOutcome::Continue);
    image.played_out();
    assert!(image.holds_content(slot));
    let to = panel.seen.locked().map(|[_, to]| to.texture);
    assert_eq!(to, Some(output.texture), "laid over the output itself");

    panel.shown.publish(Some(published(&device)));
    let _ = play(&image, &device, false);
    assert_eq!(window.recordings(), 1, "the output did not change");
    assert!(image.holds_content(slot), "still held");
}

/// A pass that draws as many vertices as its stamp.
struct DrawsItsStamp(Arc<AtomicU64>);

impl PassRecord for DrawsItsStamp {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(self.0.load(Ordering::Relaxed))
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        for _ in 0..self.0.load(Ordering::Relaxed) {
            ctx.recorder().draw(&t3dd_gpu::DrawArgs::default());
        }
        Ok(())
    }
}

/// The tape taken back is the last one recorded, never an older one: that of the image before, or
/// that of an image lost once gathered, which comes back to its place only as the next image takes
/// the list. Fault seen failing: a pass that records leaves the tape
/// before at its place, the new one finds it taken and falls, and the next image submits the
/// commands of the stamp before.
#[test]
fn a_tape_taken_back_is_the_last_recorded() {
    let (_scheduler, device) = reference();
    let (mut builder, out, objects, _) = versioned_window(&device);
    let stamp = Arc::new(AtomicU64::new(1));
    let pass = Box::new(DrawsItsStamp(Arc::clone(&stamp)));
    clear_pass(&mut builder, "draws", out, pass);
    let set = declared(builder);
    let image = output_image(&device, set, &[objects], Arc::default(), CutsMode::Precise);
    let _ = play(&image, &device, false);
    for (draws, word, lost) in [(2, 2, None), (4, 4, Some(3)), (6, 6, Some(5))] {
        if let Some(lost) = lost {
            stamp.store(lost, Ordering::Relaxed);
            open_upload_regions(&device);
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            let facts = image.facts();
            for block in 0..image.unit_count() {
                image.record(block, Some(&device), facts);
            }
            // Never played out: the image is lost with its list full.
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
        }
        stamp.store(word, Ordering::Relaxed);
        let _ = play(&image, &device, false);
        for _ in 0..2 {
            open_upload_regions(&device);
            assert_eq!(image.plan(None), ExclusiveOutcome::Continue);
            assert_eq!(image.unit_count(), 0, "its tape is taken back");
            assert_eq!(image.taken_back_draws(), draws);
            assert_eq!(image.gather(), ExclusiveOutcome::Continue);
            image.played_out();
        }
    }
}

/// Where the code of [`Panics`] panics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum PanicsAt {
    Nowhere,
    Stamp,
    Record,
}

/// A pass that panics where its test says.
struct Panics(Arc<AtomicU8>);

impl Panics {
    /// Panics when it is to at `at`.
    fn at(&self, at: PanicsAt) {
        assert!(
            self.0.load(Ordering::Relaxed) != at as u8,
            "a panic of the test"
        );
    }
}

impl PassRecord for Panics {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        self.at(PanicsAt::Stamp);
        Stamp(1)
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        self.at(PanicsAt::Record);
        Ok(())
    }
}

/// A panic of the code of a pass, as its stamp is asked or as it records, loses its image and counts
/// against its form, each time; the images after it run, on the scheduler that ran them. As it
/// records, it is a fault of the pass, by its name. Fault seen failing: the panic let out of the node
/// (issue 111), suspended for good: every image after it `Interrupted`.
#[test]
fn a_panic_of_a_pass_loses_its_images_alone() {
    for (at, loss) in [
        (PanicsAt::Stamp, ImageLoss::Interrupted),
        (PanicsAt::Record, ImageLoss::PassFault),
    ] {
        let (scheduler, device) = reference();
        let (mut builder, out, objects, _) = versioned_window(&device);
        let panics = Arc::new(AtomicU8::new(PanicsAt::Nowhere as u8));
        clear_pass(
            &mut builder,
            "clear",
            out,
            Box::new(Panics(Arc::clone(&panics))),
        );
        let outcome = OutputOutcome::new(LOST_IMAGES);
        let image = image_under(
            &device,
            declared(builder),
            &[objects],
            Arc::default(),
            &CompileInput {
                images_in_flight: 1,
                ..small_input(device.capabilities().profile().column)
            },
            outcome.clone(),
        );
        image.set_switches(WITHOUT_KEPT);
        let hooks = Hooks(Log::default());
        let compiler = scheduler.graph_compiler();
        let graph = image_graph(&compiler, &image, &hooks, ModuleName("render_graph"))
            .unwrap_or_else(|error| panic!("the graph of the image: {error}"));
        let slot = install(&scheduler, graph);
        let mut me = attach(&scheduler);
        let mut run = || {
            open_upload_regions(&device);
            run_once(&mut me, slot);
            outcome.last().lost
        };
        assert_eq!(run(), None, "{at:?}");
        for _ in 0..2 {
            panics.store(at as u8, Ordering::Relaxed);
            for lost in 1..=3 {
                assert_eq!(run(), Some(loss), "{at:?}");
                assert_eq!(outcome.lost_images(), lost, "{at:?}");
                assert!(
                    !device.upload_ring().held_by_an_image(),
                    "{at:?}: its region"
                );
            }
            panics.store(PanicsAt::Nowhere as u8, Ordering::Relaxed);
            for _ in 0..4 {
                assert_eq!(run(), None, "{at:?}: the next image runs");
            }
        }
        let fault = (at == PanicsAt::Record).then_some(crate::nodes::PassFault {
            pass: name_key("clear"),
            code: crate::codes::PASS_PANICKED,
        });
        assert_eq!(image.notes().take_fault(), fault);
    }
}

/// The last image planned is said with the number the conductor gave it, never that of the graph.
/// Faults to see failing: the number of the graph given for that of the conductor; an image no conductor
/// numbered said under the one before.
#[test]
fn the_last_image_is_said_with_its_number() {
    let counts = crate::nodes::OutputCounts::default();
    assert_eq!(counts.last_image(), (0, None));
    counts.count_image(Some(41));
    assert_eq!(counts.last_image(), (1, Some(41)));
    counts.count_image(None);
    assert_eq!(counts.last_image(), (2, None));
    counts.count_image(Some(0));
    assert_eq!(counts.last_image(), (3, Some(0)));
}

/// An image read while others are planned is never given the number of another. Fault to see failing:
/// the count and the number written without a mark between them.
#[test]
fn an_image_never_takes_the_number_of_another() {
    t3dd_base::test_support::within_limit(|| {
        const IMAGES: u64 = 20_000;
        const APART: u64 = 1_000;
        let counts = Arc::new(crate::nodes::OutputCounts::default());
        let read = Arc::clone(&counts);
        let reader = std::thread::spawn(move || {
            loop {
                let (images, number) = read.last_image();
                if let Some(number) = number {
                    assert_eq!(number, images + APART);
                }
                if images == IMAGES {
                    break;
                }
            }
        });
        for image in 1..=IMAGES {
            counts.count_image(Some(image + APART));
        }
        reader
            .join()
            .unwrap_or_else(|_| panic!("the reading of the images"));
    });
}
