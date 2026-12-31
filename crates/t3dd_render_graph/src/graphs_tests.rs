//! The tests of the outputs and their point of service on the reference backend
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/002-architecture.md` §3.3, §3.7, §3.9, §3.10, §12), each named by the fault it
//! catches.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{allocations_of, name_key};
use t3dd_base::{ModuleName, MonotonicClock};
use t3dd_gpu::{
    BindIndex, BufferDesc, BufferId, BufferUsage, GpuDevice, LoadAction, MemoryKind, StoreAction,
    TextureDesc, TextureFormat, TextureId, TextureUsage,
};
use t3dd_module::BackgroundTicket;
use t3dd_tasks::{
    AttachedRole, AttachedThread, BoundGraph, CoreOccupancy, GraphCompiler, GraphSlot, Scheduler,
};

use crate::compile::{Footprint, FootprintSource, OrderMode, ResourceShape};
use crate::compile_work::fake::{FakePoster, serve_through};
use crate::compile_work::{CompileEnd, CompileWork};
use crate::current::{CurrentTexture, FirstEntry, TextureCell};
use crate::declare::{
    ContributionId, DeclaredBufferDesc, DeclaredResource, DeclaredTexture, DeclaredTextureDesc,
    Extent, ImportedBuffer, ImportedTexture, PassSet, PassSetBuilder, ReadStage, Use, UseToken,
};
use crate::error::RenderGraphError;
use crate::graphs::{
    CardDesc, DESCRIBED, FootprintsOf, GraphBefore, GraphSettings, OutputFacts, RenderGraphs,
    RenderOutputId, Said, ServeReport, TrialState, device_footprints,
};
use crate::nodes::OutputImage;
use crate::nodes_tests::{Clear, Hooks, Log, reference, run_once, target};
use crate::output::{ImageLoss, OutputDesc, OutputExtent, OutputHooks, OutputOutcome};
use crate::record::{Bound, ImageFacts, PassContext, PassRecord, RecordFault, Stamp};
use crate::test_kit::{
    Nothing, Owner, SWITCHES, ShownWindow, attach, clear_pass, copy_pass, declared, install,
    install_at, owner_service, position, reserve, scaled, test_account, test_name, texel_bytes,
    whole,
};
use crate::version::VersionCell;

/// Fixed (test): the alignment of the footprints of the tests, past any API's.
const ALIGN: u64 = 1 << 16;
/// Fixed (test): the factor of the footprints of the tests over the texels: generous, so that a
/// resource placed in an arena never meets the next one on any backend.
const ROOM: u64 = 4;
/// Fixed (test): the extent of most outputs of the tests.
const WINDOW: [u32; 2] = [16, 16];
/// Fixed (test): the places of the queue of the contributions of most tests.
const PLACES: usize = 4;

/// Footprints past what any backend asks.
struct Generous;

impl FootprintSource for Generous {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        Ok(Footprint {
            bytes: (texel_bytes(shape) * ROOM).div_ceil(ALIGN) * ALIGN,
            align: ALIGN,
        })
    }
}

/// A share of one source of footprints, given to a compilation.
struct Share(Arc<dyn FootprintSource + Send + Sync>);

impl FootprintSource for Share {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        self.0.footprint(shape)
    }
}

/// `footprints` shared by every compilation, whatever the device of its output.
fn shared(footprints: Arc<dyn FootprintSource + Send + Sync>) -> FootprintsOf {
    Box::new(move |_| Box::new(Share(Arc::clone(&footprints))))
}

/// A builder of a contribution and its window, `imported`, drawn into then sampled.
fn into_window(imported: ImportedTexture) -> (PassSetBuilder, DeclaredTexture) {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        imported,
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    (builder, out)
}

/// A builder of a contribution and its window, the one texture `texture` read through the cell
/// `version`.
pub(crate) fn fixed_window(
    texture: TextureId,
    version: VersionCell,
) -> (PassSetBuilder, DeclaredTexture) {
    into_window(ImportedTexture::Fixed { texture, version })
}

/// The settings of the tests.
pub(crate) fn settings() -> GraphSettings {
    GraphSettings {
        order: OrderMode::Memory,
        alias: true,
        cuts: None,
        arena: None,
        headroom_permille: 125,
        warn_permille: 250,
        switches: SWITCHES,
        limit_passes: 64,
        limit_resources: 64,
        timing: true,
        unused_window_ns: 1_000,
        shrink_after_ns: 1_000,
        release_after_ns: 1_000,
        neutral_buffer_bytes: 256,
        timing_images: 8,
        history_ns: 1_000,
        trial_lost_images: 2,
        retry_after_ns: 20,
    }
}

/// The outputs of the tests under `settings`, their contributions through a queue of `places`,
/// the source of the footprints of each compilation made by `footprints`.
fn graphs_of(settings: GraphSettings, places: usize, footprints: FootprintsOf) -> RenderGraphs {
    RenderGraphs::new(
        ModuleName("render_graph"),
        settings,
        NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN),
        test_account(),
        footprints,
        MonotonicClock::start(),
    )
}

/// The outputs of the tests, their contributions through a queue of `places`.
fn graphs(places: usize) -> RenderGraphs {
    graphs_of(settings(), places, shared(Arc::new(Generous)))
}

/// The outputs of the tests, their footprints read by `footprints`.
fn graphs_with(footprints: Arc<dyn FootprintSource + Send + Sync>) -> RenderGraphs {
    graphs_of(settings(), PLACES, shared(footprints))
}

/// The outputs of the tests, their footprints asked of the device of each, as the module does.
fn graphs_on_devices() -> RenderGraphs {
    let footprints =
        device_footprints(test_account()).unwrap_or_else(|error| panic!("the sources: {error}"));
    graphs_of(settings(), PLACES, footprints)
}

/// The outputs of the tests, their transients in an arena per image in flight.
fn graphs_per_image() -> RenderGraphs {
    graphs_of(
        GraphSettings {
            arena: Some(crate::policy::ArenaScope::Image),
            ..settings()
        },
        PLACES,
        shared(Arc::new(Generous)),
    )
}

/// The scene of the tests in `builder`: a transient of `permille` of the output's extent.
fn scene_texture(builder: &mut PassSetBuilder, permille: u32) -> DeclaredTexture {
    builder.texture(
        name_key("scene"),
        &scaled(TextureFormat::Rgba8Unorm, permille),
    )
}

/// A window of the tests: a target of the device, imported through the cell `version`.
struct Window {
    texture: TextureId,
    version: VersionCell,
}

impl Window {
    /// A target made on `device`, read through a cell of its own.
    fn on(device: &GpuDevice) -> Self {
        Self {
            texture: target(device).0,
            version: VersionCell::new(),
        }
    }

    /// A builder of a contribution that imports the window.
    fn builder(&self) -> (PassSetBuilder, DeclaredTexture) {
        fixed_window(self.texture, self.version.clone())
    }

    /// A clear of the window, its code saying `word` at each recording, stamped alike: the same
    /// declarations at each call.
    fn clear(&self, log: &Log, word: &'static str) -> PassSet {
        let (mut builder, out) = self.builder();
        clear_pass(
            &mut builder,
            "clear",
            out,
            Box::new(Says(Arc::clone(log), word)),
        );
        declared(builder)
    }

    /// The clear of `clear`, its pass reading besides a texture nothing writes: refused at its
    /// compilation (`render_graph.read_before_write`), its code saying `word`.
    fn refused_clear(&self, log: &Log, word: &'static str) -> PassSet {
        let (mut builder, out) = self.builder();
        let ghost = builder.texture(name_key("ghost"), &whole(TextureFormat::Rgba8Unorm));
        let mut pass = builder.pass(name_key("clear"));
        pass.sample(ghost, ReadStage::Fragment, None);
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Box::new(Says(Arc::clone(log), word)));
        declared(builder)
    }

    /// A scene drawn into a transient, its code saying `word`, then copied into the window: the
    /// same declarations at each call, a form on the arena of its device.
    fn scene(&self, log: &Log, word: &'static str) -> PassSet {
        let (mut builder, out) = self.builder();
        let scene = scene_texture(&mut builder, 1_000);
        clear_pass(
            &mut builder,
            "draw",
            scene,
            Box::new(Says(Arc::clone(log), word)),
        );
        copy_pass(
            &mut builder,
            "show",
            scene,
            out,
            Box::new(Says(Arc::clone(log), "show")),
        );
        declared(builder)
    }
}

/// A scene drawn into a transient of the output's extent, copied into the window: two passes.
pub(crate) fn contribution(device: &GpuDevice, log: &Log, permille: u32) -> PassSet {
    let (mut builder, out) = Window::on(device).builder();
    let scene = scene_texture(&mut builder, permille);
    clear_pass(&mut builder, "draw", scene, Clear::of(log));
    copy_pass(&mut builder, "show", scene, out, Clear::of(log));
    declared(builder)
}

/// The output `name` of `extent` on `device`: one image in flight, no guard band, one view, its
/// owner the one nobody watches.
#[track_caller]
fn output_desc(
    scheduler: &Scheduler,
    device: &Arc<GpuDevice>,
    name: &str,
    extent: [u32; 2],
) -> OutputDesc {
    let access = match device.image_access() {
        Ok(access) => access,
        Err(error) => panic!("the gate: {error}"),
    };
    OutputDesc {
        name: name_key(name),
        access,
        images_in_flight: 1,
        extent,
        guard_band_permille: 0,
        views: 1,
        owner: owner_service(scheduler),
    }
}

/// The nodes of the owner of the tests, saying into `log`.
fn hooks(log: &Log) -> Box<dyn OutputHooks> {
    Box::new(Hooks(Arc::clone(log)))
}

/// The output of `desc` opened on `graphs`, its nodes `hooks`.
#[track_caller]
fn open_desc(
    graphs: &mut RenderGraphs,
    desc: OutputDesc,
    hooks: Box<dyn OutputHooks>,
) -> RenderOutputId {
    match graphs.open_output(desc, hooks) {
        Ok(id) => id,
        Err(error) => panic!("opened: {error}"),
    }
}

/// An output of `name` of `extent` on `device`.
#[track_caller]
fn open(
    graphs: &mut RenderGraphs,
    (scheduler, device): (&Scheduler, &Arc<GpuDevice>),
    name: &str,
    extent: [u32; 2],
    log: &Log,
) -> RenderOutputId {
    let desc = output_desc(scheduler, device, name, extent);
    open_desc(graphs, desc, hooks(log))
}

/// An output opened on the reference device, the outputs of the tests around it: what most tests
/// begin with.
pub(crate) struct Opened {
    pub(crate) graphs: RenderGraphs,
    pub(crate) id: RenderOutputId,
    pub(crate) log: Log,
    pub(crate) compiler: GraphCompiler,
    // Dropped last: the device outlives the outputs that hold its objects.
    pub(crate) device: Arc<GpuDevice>,
    pub(crate) scheduler: Scheduler,
}

impl Opened {
    /// The output `window` of 16 by 16, its contributions through a queue of `places`.
    pub(crate) fn new(places: usize) -> Self {
        Self::sized(places, WINDOW)
    }

    /// The output `window` of `extent`, its contributions through a queue of `places`.
    fn sized(places: usize, extent: [u32; 2]) -> Self {
        Self::named(graphs(places), "window", extent)
    }

    /// The output `window` of 16 by 16 on `graphs`.
    fn with(graphs: RenderGraphs) -> Self {
        Self::named(graphs, "window", WINDOW)
    }

    /// The output `name` of `extent` on `graphs`.
    fn named(graphs: RenderGraphs, name: &str, extent: [u32; 2]) -> Self {
        Self::around(graphs, |graphs, on, log| {
            open(graphs, on, name, extent, log)
        })
    }

    /// The output `window` of two images in flight, its transients in an arena per image in
    /// flight.
    fn two_images() -> Self {
        Self::around(graphs_per_image(), |graphs, (scheduler, device), log| {
            let desc = OutputDesc {
                images_in_flight: 2,
                ..output_desc(scheduler, device, "window", WINDOW)
            };
            open_desc(graphs, desc, hooks(log))
        })
    }

    /// The output that `open` opens on `graphs`, the device and the log of the tests.
    fn around(
        graphs: RenderGraphs,
        open: impl FnOnce(&mut RenderGraphs, (&Scheduler, &Arc<GpuDevice>), &Log) -> RenderOutputId,
    ) -> Self {
        Self::around_device(reference(), graphs, open)
    }

    /// The output `window` of 16 by 16 on a device opened with `options`.
    fn on(options: &t3dd_gpu::DeviceOptions) -> Self {
        let pair = crate::nodes_tests::reference_with(options);
        Self::around_device(pair, graphs(PLACES), |graphs, on, log| {
            open(graphs, on, "window", WINDOW, log)
        })
    }

    /// The output that `open` opens on `graphs`, on `device`.
    fn around_device(
        (scheduler, device): (Scheduler, Arc<GpuDevice>),
        mut graphs: RenderGraphs,
        open: impl FnOnce(&mut RenderGraphs, (&Scheduler, &Arc<GpuDevice>), &Log) -> RenderOutputId,
    ) -> Self {
        let log: Log = Arc::default();
        let id = open(&mut graphs, (&scheduler, &device), &log);
        Self {
            compiler: scheduler.graph_compiler(),
            graphs,
            id,
            log,
            device,
            scheduler,
        }
    }

    /// Another output `name` of 16 by 16 on the same device, its nodes saying into the log.
    pub(crate) fn open(&mut self, name: &str) -> RenderOutputId {
        let on = (&self.scheduler, &self.device);
        open(&mut self.graphs, on, name, WINDOW, &self.log)
    }

    /// The scene of the tests at `permille`, its passes saying into the log.
    pub(crate) fn scene(&self, permille: u32) -> PassSet {
        contribution(&self.device, &self.log, permille)
    }

    /// `set` deposited on the output `id`, a place free.
    #[track_caller]
    pub(crate) fn deposit_set(&self, id: RenderOutputId, set: PassSet) {
        assert!(self.graphs.sink().deposit(id, set).is_ok(), "deposited");
    }

    /// The scene of the tests at `permille` deposited on the output `id`.
    #[track_caller]
    fn deposit_on(&self, id: RenderOutputId, permille: u32) {
        self.deposit_set(id, self.scene(permille));
    }

    /// The scene of the tests at `permille` deposited on the output opened first.
    #[track_caller]
    fn deposit(&self, permille: u32) {
        self.deposit_on(self.id, permille);
    }

    /// The outputs served at `now` as the host would, every work posted played: what was done.
    fn serve(&mut self, now: u64) -> ServeReport {
        serve_through(&mut self.graphs, &self.compiler, now)
    }

    /// The point of service at `now`, its works posted to `poster`: what it did.
    fn post(&mut self, now: u64, poster: &mut FakePoster) -> ServeReport {
        self.graphs.serve(&self.compiler, now, poster)
    }

    /// The outputs served at 0: one form compiled, or the refusal of the output said.
    #[track_caller]
    pub(crate) fn compile_once(&mut self) {
        let compiled = self.serve(0).compiled;
        assert_eq!(compiled, 1, "{:?}", self.graphs.failure(self.id));
    }

    /// The scene of the tests deposited on the output opened first, and compiled.
    #[track_caller]
    fn deposit_and_compile(&mut self) {
        self.deposit(1_000);
        self.compile_once();
    }

    /// The extent of the output opened first, to write as its owner does.
    #[track_caller]
    fn extent(&self) -> OutputExtent {
        match self.graphs.extent_handle(self.id) {
            Ok(extent) => extent,
            Err(error) => panic!("the extent: {error}"),
        }
    }

    /// The form in place of the output opened first.
    #[track_caller]
    fn image(&self) -> Arc<OutputImage> {
        match self.graphs.image(self.id) {
            Some(image) => image,
            None => panic!("a form of the output"),
        }
    }

    /// The form in place of the output `id`, held, to tell whether it changed by
    /// `same_image`: held, its memory is never given to a new form; nothing without one.
    fn image_held(&self, id: RenderOutputId) -> Option<Arc<OutputImage>> {
        self.graphs.image(id)
    }

    /// Whether the form in place of the output `id` is `held`, the same object.
    fn same_image(&self, id: RenderOutputId, held: Option<&Arc<OutputImage>>) -> bool {
        match (self.graphs.image(id), held) {
            (Some(now), Some(held)) => Arc::ptr_eq(&now, held),
            (None, None) => true,
            _ => false,
        }
    }

    /// The capacity of the form in place of the output opened first; nothing without one.
    fn capacity(&self) -> [u32; 2] {
        self.graphs
            .image(self.id)
            .map(|image| image.form().capacity())
            .unwrap_or_default()
    }

    /// What the output opened first says of itself.
    #[track_caller]
    fn facts(&self) -> OutputFacts {
        match self.graphs.output_facts(self.id) {
            Some(facts) => facts,
            None => panic!("the output"),
        }
    }

    /// The graph of the image of the output `id`, ready, taken as its owner does: said in force,
    /// then its form proved, as after its first image.
    #[track_caller]
    fn ready(&mut self, id: RenderOutputId) -> BoundGraph {
        match self.take_and_answer(id) {
            Some(graph) => graph,
            None => panic!("a graph of the image"),
        }
    }

    /// Whether a graph of the output `id` was ready: taken, said in force, its form proved.
    #[track_caller]
    fn takes(&mut self, id: RenderOutputId) -> bool {
        self.take_and_answer(id).is_some()
    }

    /// The graph ready of the output `id`, said in force, its form proved.
    #[track_caller]
    fn take_and_answer(&mut self, id: RenderOutputId) -> Option<BoundGraph> {
        let graph = self.graphs.take_ready_graph(id)?;
        assert_eq!(self.graphs.graph_in_force(id), Ok(()));
        let form = self.graphs.image(id).map_or(0, |image| image.number());
        assert_eq!(self.graphs.form_proved(id, form), Ok(()));
        Some(graph)
    }

    /// The graph ready of the output opened first installed at `slot` and said in force: its form
    /// is on trial. Its number.
    #[track_caller]
    fn tried_at(&mut self, slot: GraphSlot) -> u64 {
        let id = self.id;
        let Some(graph) = self.graphs.take_ready_graph(id) else {
            panic!("a graph of the image");
        };
        self.exchange(slot, graph);
        self.image().number()
    }

    /// Installs `graph` at `slot` in place of the graph there, and says it in force.
    #[track_caller]
    fn exchange(&mut self, slot: GraphSlot, graph: BoundGraph) {
        let _ = self.scheduler.clear_graph(slot);
        install_at(&self.scheduler, slot, graph);
        assert_eq!(self.graphs.graph_in_force(self.id), Ok(()));
    }

    /// The graph of the form proved before `form`, which is rejected.
    #[track_caller]
    fn graph_before(&mut self, form: u64) -> BoundGraph {
        match self.graphs.graph_before(self.id, form, &self.compiler) {
            Ok(GraphBefore::Graph(graph)) => graph,
            Ok(_) => panic!("a form proved before"),
            Err(error) => panic!("the graph before: {error}"),
        }
    }

    /// How the last image of the output opened first ended.
    #[track_caller]
    fn outcome(&self) -> OutputOutcome {
        match self.graphs.outcome_handle(self.id) {
            Ok(outcome) => outcome,
            Err(error) => panic!("the outcome: {error}"),
        }
    }

    /// The graph of the image of the output opened first, ready, installed on a slot of its own,
    /// and the thread of the test that runs it.
    #[track_caller]
    fn install_ready(&mut self) -> (AttachedThread, GraphSlot) {
        let graph = self.ready(self.id);
        let me = attach(&self.scheduler);
        (me, install(&self.scheduler, graph))
    }

    /// The graph of the image of the output opened first, ready, installed at `slot` in place of
    /// the graph there.
    #[track_caller]
    fn take_into(&mut self, slot: GraphSlot) {
        let graph = self.ready(self.id);
        let _ = self.scheduler.clear_graph(slot);
        install_at(&self.scheduler, slot, graph);
    }

    /// Plays the work of `ticket` taken from `poster` and hands its end: what that did.
    #[track_caller]
    fn end(&mut self, poster: &mut FakePoster, ticket: BackgroundTicket, now: u64) -> ServeReport {
        let mut work = taken(poster, ticket);
        work.run(false);
        self.graphs
            .compile_ended(ticket, CompileEnd::Finished(work), &self.compiler, now)
    }

    /// The work of `ticket` taken from `poster` unplayed, its end handed `Interrupted` at `now`.
    fn interrupt(&mut self, poster: &mut FakePoster, ticket: BackgroundTicket, now: u64) {
        let _ = poster.take(ticket);
        let _ = self
            .graphs
            .compile_ended(ticket, CompileEnd::Interrupted, &self.compiler, now);
    }

    /// The scene of the tests deposited on the output opened first, its compilation posted at 0
    /// to `poster`: the ticket of the work.
    #[track_caller]
    fn deposit_and_post(&mut self, poster: &mut FakePoster) -> BackgroundTicket {
        self.deposit(1_000);
        assert_eq!(self.post(0, poster).posted, 1);
        last_ticket(poster)
    }

    /// Plays the last work posted to `poster` and hands its end: what that did.
    #[track_caller]
    fn end_last(&mut self, poster: &mut FakePoster, now: u64) -> ServeReport {
        let ticket = last_ticket(poster);
        self.end(poster, ticket, now)
    }

    /// The output opened first resized past its capacity, then served at 1: its compilation
    /// posted to `poster`. The extent, and the ticket of the work.
    #[track_caller]
    fn resized_and_posted(&mut self, poster: &mut FakePoster) -> (OutputExtent, BackgroundTicket) {
        let extent = self.extent();
        extent.write([400, 400]);
        assert_eq!(self.post(1, poster).posted, 1);
        (extent, last_ticket(poster))
    }
}

/// The work of `ticket`, taken from `poster`.
#[track_caller]
fn taken(poster: &mut FakePoster, ticket: BackgroundTicket) -> Box<CompileWork> {
    match poster.take(ticket) {
        Some(work) => work,
        None => panic!("the work of {ticket:?}"),
    }
}

/// The thread of the test, a participant of `scheduler`; a slot of it, empty.
#[track_caller]
fn attached_with_slot(scheduler: &Scheduler) -> (AttachedThread, GraphSlot) {
    (attach(scheduler), reserve(scheduler))
}

/// The first texture the case `case` of the first pass of `image` names.
fn first_texture(image: &OutputImage, case: u32) -> Option<TextureId> {
    image.bound().case(0, case).and_then(|case| {
        case.bound.iter().find_map(|bound| match bound {
            Bound::Texture { texture, .. } => Some(*texture),
            Bound::Buffer { .. } => None,
        })
    })
}

/// The uses said never bound since `graphs` was last read.
fn unused_said(graphs: &mut RenderGraphs) -> usize {
    graphs
        .take_said()
        .filter(|said| matches!(said, crate::graphs::Said::Unused { .. }))
        .count()
}

/// Opened, a contribution deposited, served: a graph of the image ready, which runs and records
/// both passes; served again without change, nothing compiles. Fault seen failing: the key of
/// shape made of the number of the service, a form compiled at each service.
#[test]
fn shape_unchanged_compiles_nothing() {
    let mut opened = Opened::sized(PLACES, [32, 32]);
    opened.deposit_and_compile();
    assert_eq!(
        opened.serve(0).compiled,
        0,
        "an unchanged shape compiles nothing"
    );
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    assert_eq!(
        opened
            .log
            .lock()
            .map(|said| said.clone())
            .unwrap_or_default(),
        ["head", "record", "record", "lock", "notice"]
    );
}

/// An extent that moves under the capacity compiles nothing; one past it compiles a form of a
/// larger capacity. Fault seen failing: the capacity compared to the extent of the last form,
/// every glide compiled again.
#[test]
fn extent_change_under_capacity_never_recompiles() {
    let mut opened = Opened::sized(PLACES, [64, 64]);
    opened.deposit(500);
    assert_eq!(opened.serve(0).compiled, 1);
    let extent = opened.extent();
    extent.write([40, 70]);
    assert_eq!(
        opened.serve(0).compiled,
        0,
        "under the headroom of an eighth"
    );
    extent.write([200, 64]);
    assert_eq!(opened.serve(0).compiled, 1, "past the capacity");
    let capacity = opened.capacity();
    assert!(
        capacity[0] >= 200,
        "the new capacity holds the extent: {capacity:?}"
    );
}

/// A full queue gives the contribution back, at once. Fault seen failing: a deposit that waits
/// for a place.
#[test]
fn contributions_never_wait() {
    let opened = Opened::sized(1, [8, 8]);
    let sink = opened.graphs.sink();
    assert!(sink.deposit(opened.id, opened.scene(1_000)).is_ok());
    assert!(
        sink.deposit(opened.id, opened.scene(1_000)).is_err(),
        "the second comes back"
    );
}

/// Without an output, a point of service compiles nothing and allocates nothing. Fault seen
/// failing: a table of the outputs rebuilt at each service.
#[test]
fn render_graph_without_outputs_costs_nothing() {
    let (scheduler, _device) = reference();
    let mut graphs = graphs(PLACES);
    let compiler = scheduler.graph_compiler();
    let _ = serve_through(&mut graphs, &compiler, 0);
    let counted = allocations_of!(|| {
        let report = serve_through(&mut graphs, &compiler, 0);
        assert_eq!(report.compiled, 0);
    });
    assert_eq!(counted, 0);
}

/// A second output whose transients need more than the arena of the device holds makes it
/// anew; the first output is bound again on it at the service its end calls, its kept tapes given
/// up with its old form, nothing compiled. Fault seen failing: the first output left on the heap
/// given back.
#[test]
fn arena_change_drops_the_kept_tapes_of_its_forms() {
    let mut opened = Opened::named(graphs(PLACES), "small", WINDOW);
    let small = opened.id;
    let large = opened.open("large");
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).arenas, 1);
    let before = opened.image_held(small);
    opened.deposit_on(large, 4_000);
    let report = opened.serve(0);
    assert_eq!(report.arenas, 1, "the arena grows for the large output");
    assert_eq!(report.compiled, 1, "the large output alone is compiled");
    assert_eq!(
        report.rebound, 1,
        "the small output is bound again on the new arena"
    );
    assert!(
        !opened.same_image(small, before.as_ref()),
        "a new form, without the kept tapes of the old one"
    );
}

/// A capacity larger than a new form would take is kept for `shrink_after_ms`, then a smaller
/// form gives the memory back. Fault seen failing: a capacity never made smaller, the memory of a
/// window shrunk kept for its whole life.
#[test]
fn a_capacity_too_large_shrinks_after_its_wait() {
    let mut opened = Opened::sized(PLACES, [200, 200]);
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    opened.extent().write([64, 64]);
    assert_eq!(opened.serve(10).compiled, 0, "kept during its wait");
    assert!(
        opened.graphs.next_due().is_some(),
        "the module asks to be served after the wait"
    );
    assert_eq!(opened.serve(2_000).compiled, 1, "made smaller after it");
    let capacity = opened.capacity();
    assert!(capacity[0] < 200, "{capacity:?}");
}

/// An arena that no form needs any more is given back after `release_after_ms`. Fault seen
/// failing: the heaps of a closed window held until the module stops.
#[test]
fn an_arena_without_forms_is_given_back_after_its_wait() {
    let mut opened = Opened::sized(PLACES, [32, 32]);
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).arenas, 1);
    assert!(opened.graphs.close_output(opened.id).is_ok());
    assert_eq!(opened.serve(10).arenas_released, 0, "kept during its wait");
    assert_eq!(opened.serve(5_000).arenas_released, 1);
}

/// What a pass of a second contribution saw of the tokens it was given.
#[derive(Default)]
struct Seen {
    /// The index `bind` gave for the token of the other contribution.
    foreign_index: core::sync::atomic::AtomicU64,
    /// Whether the block of the other contribution resolved.
    foreign_block: core::sync::atomic::AtomicU64,
    /// The texture its own token names.
    own_texture: std::sync::Mutex<Option<TextureId>>,
}

/// A pass that binds a token and a block of another contribution, and asks the texture of its
/// own token.
struct Foreign {
    foreign: UseToken,
    block: crate::declare::ImageBlockId,
    own: UseToken,
    seen: Arc<Seen>,
}

impl PassRecord for Foreign {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        self.seen
            .foreign_index
            .store(u64::from(ctx.bind(self.foreign).0), Ordering::Relaxed);
        self.seen.foreign_block.store(
            u64::from(ctx.image_block(self.block).is_some()),
            Ordering::Relaxed,
        );
        if let Ok(mut texture) = self.seen.own_texture.lock() {
            *texture = ctx.texture(self.own);
        }
        Ok(())
    }
}

/// The pass `first` of `builder`, a clear of `out` saying into `log`: the token of its use, for
/// a pass that has no right to it.
fn foreign_token(builder: &mut PassSetBuilder, out: DeclaredTexture, log: &Log) -> UseToken {
    clear_pass(builder, "first", out, Clear::of(log))
}

/// The texture the own token of a pass of `seen` named.
fn own_texture(seen: &Seen) -> Option<TextureId> {
    seen.own_texture
        .lock()
        .map(|texture| *texture)
        .ok()
        .flatten()
}

/// A token and an image block of another contribution, of the same ranks as the pass's own,
/// resolve to nothing in it, each refusal counted; its own token names its texture of the card,
/// for a copy. The neutral index the refusal gives is a texture of its own, never one of the
/// form. Fault seen failing: the token of the other contribution resolved by its ranks alone,
/// the pass reading a resource it never declared; the neutral index the first texture of the form.
#[test]
fn a_token_of_another_contribution_resolves_to_nothing() {
    let mut opened = Opened::sized(PLACES, [8, 8]);
    let window = Window::on(&opened.device);
    let (mut first, out) = window.builder();
    let block = first.image_block(name_key("first_block"), 16);
    let foreign = foreign_token(&mut first, out, &opened.log);
    let first = declared(first);
    let mut second = PassSetBuilder::new(ContributionId(2), 1);
    let scene = scene_texture(&mut second, 1_000);
    let view = second.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    assert!(
        second
            .export_texture(view, Use::Sampled(ReadStage::Fragment))
            .is_ok()
    );
    // A block of its own at the rank of the other's: the rank alone would resolve.
    second.image_block(name_key("second_block"), 16);
    let seen = Arc::new(Seen::default());
    let mut pass = second.pass(name_key("second"));
    let own = pass
        .color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.color(view, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Foreign {
        foreign,
        block,
        own,
        seen: Arc::clone(&seen),
    }));
    let mut show = second.pass(name_key("show"));
    show.sample(scene, ReadStage::Fragment, None);
    show.color(view, LoadAction::Load, StoreAction::Store);
    show.record(Clear::of(&opened.log));
    opened.deposit_set(opened.id, first);
    opened.deposit_set(opened.id, declared(second));
    opened.compile_once();
    let (mut me, slot) = opened.install_ready();
    let image = opened.image();
    run_once(&mut me, slot);
    let neutral = image.neutral();
    assert_eq!(
        seen.foreign_index.load(Ordering::Relaxed),
        u64::from(neutral.texture_index.0),
        "the neutral index"
    );
    assert_eq!(seen.foreign_block.load(Ordering::Relaxed), 0);
    assert_eq!(image.counts.tokens_refused.load(Ordering::Relaxed), 2);
    let named = own_texture(&seen);
    assert!(named.is_some(), "its own token names its texture");
    assert_ne!(named, Some(window.texture), "the scene, not the window");
    for position in 0..image.form().passes.len() {
        let case = image
            .bound()
            .case(position, 0)
            .unwrap_or_else(|| panic!("the case of the pass {position}"));
        assert!(
            case.bound.iter().all(|bound| match bound {
                Bound::Texture { index, .. } | Bound::Buffer { index, .. } =>
                    *index != neutral.texture_index && *index != neutral.buffer_index,
            }),
            "the neutral objects are none of the form's: pass {position}"
        );
    }
}

/// The objects of the tests' account of `sort`, of every sort without one, the device holds and
/// does not retire.
fn live_of(device: &GpuDevice, sort: Option<t3dd_gpu::ResourceSort>) -> usize {
    let account = test_account();
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut count = 0;
    loop {
        let next = device.resource_list(sort, Some(account), cursor, 64, &mut out);
        count += out.iter().filter(|entry| !entry.retiring).count();
        match next {
            Some(next) => cursor = next,
            None => return count,
        }
    }
}

/// Whether the device holds `texture` and does not retire it.
fn alive(device: &GpuDevice, texture: TextureId) -> bool {
    device
        .resource(t3dd_gpu::DeviceObject::Texture(texture))
        .is_some_and(|entry| !entry.retiring)
}

/// The objects of the card of the tests' account the device holds and does not retire.
fn live(device: &GpuDevice) -> usize {
    live_of(device, None)
}

/// The heaps of the tests' account the device holds and does not retire.
fn live_heaps(device: &GpuDevice) -> usize {
    live_of(device, Some(t3dd_gpu::ResourceSort::Heap))
}

/// The nodes of an owner that refuse to be placed once `broken`: a head ordered after a node
/// that is not.
struct Breaking {
    log: Log,
    broken: Arc<AtomicBool>,
}

impl OutputHooks for Breaking {
    fn head(&self, image: &Arc<OutputImage>) -> Vec<t3dd_tasks::NodeSpec> {
        let mut nodes = Hooks(Arc::clone(&self.log)).head(image);
        if self.broken.load(Ordering::Relaxed) {
            for node in &mut nodes {
                node.order
                    .push(t3dd_tasks::OrderConstraint::After(usize::MAX));
            }
        }
        nodes
    }

    fn before_submit(&self, image: &Arc<OutputImage>) -> Option<t3dd_tasks::NodeSpec> {
        Hooks(Arc::clone(&self.log)).before_submit(image)
    }

    fn after_submit(&self, image: &Arc<OutputImage>) -> Vec<t3dd_tasks::NodeSpec> {
        Hooks(Arc::clone(&self.log)).after_submit(image)
    }
}

/// A form refused after its objects were made gives them back, by the code of what refused it;
/// refused again on a later arena, it is tried once, not at each service. Fault seen failing: the
/// objects of a refused form held for the life of the module; a refusal tried and said at every
/// point of service, under the code of an unknown output.
#[test]
fn a_refused_form_gives_back_what_it_made_and_is_tried_once() {
    let broken = Arc::new(AtomicBool::new(false));
    let mut opened = Opened::around(graphs(PLACES), |graphs, (scheduler, device), log| {
        let hooks = Box::new(Breaking {
            log: Arc::clone(log),
            broken: Arc::clone(&broken),
        });
        let desc = output_desc(scheduler, device, "window", WINDOW);
        open_desc(graphs, desc, hooks)
    });
    let id = opened.id;
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    let before = live(&opened.device);
    broken.store(true, Ordering::Relaxed);
    // A larger output grows the arena: the first is bound again, and refused.
    let large = opened.open("large");
    opened.deposit_on(large, 4_000);
    let report = opened.serve(0);
    assert_eq!(report.failed, 1, "the rebinding refused");
    let failure = opened.graphs.failure(id);
    assert!(
        matches!(failure, Some(crate::RenderGraphError::Refused { .. })),
        "{failure:?}"
    );
    let _ = opened.takes(large);
    assert_eq!(opened.serve(0).failed, 0, "not tried again");
    assert_eq!(opened.serve(0).failed, 0, "not tried again");
    let after = live(&opened.device);
    // The large output made its own objects: only those, and the arena it grew, are more.
    let image = opened
        .graphs
        .image(large)
        .unwrap_or_else(|| panic!("the large output"));
    let made_by_large = image.form().resources.len();
    assert!(
        after <= before + made_by_large + 1,
        "before {before}, after {after}: the refused form gave its objects back"
    );
}

/// The objects of a form replaced stay until an image of the new one left: through the taking of
/// the new graph, through its exchange, an image of the old graph passes; then they go. Fault seen
/// failing: the objects given back as the owner takes the new graph, the old one, still in the
/// stage, recording on handles gone.
#[test]
fn the_objects_of_a_form_stay_until_the_new_one_draws() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_and_compile();
    opened.take_into(slot);
    let first = opened.image();
    let scene = first_texture(&first, 0).unwrap_or_else(|| panic!("the scene"));
    opened.deposit(500);
    opened.compile_once();
    let Some(graph) = opened.graphs.take_ready_graph(id) else {
        panic!("a graph of the new form");
    };
    assert_eq!(opened.facts().trial, TrialState::Waiting);
    let in_force = |opened: &Opened| opened.graphs.form_in_force(id);
    assert_eq!(in_force(&opened), Some(first.number()));
    // Taken, not exchanged: the old graph still draws.
    run_once(&mut me, slot);
    assert_eq!(opened.outcome().last().lost, None, "the old graph passes");
    assert_eq!(opened.outcome().last().form, first.number());
    let _ = opened.scheduler.clear_graph(slot);
    install_at(&opened.scheduler, slot, graph);
    assert_eq!(opened.graphs.graph_in_force(id), Ok(()));
    assert_eq!(opened.facts().trial, TrialState::OnTrial);
    // Fault that turns it red: the newest form said, whether or not its graph draws.
    assert_eq!(in_force(&opened), Some(opened.image().number()));
    assert!(
        alive(&opened.device, scene),
        "kept while the new form is tried"
    );
    run_once(&mut me, slot);
    let end = opened.outcome().last();
    assert_eq!((end.form, end.lost), (opened.image().number(), None));
    assert_eq!(opened.graphs.form_proved(id, first.number()), Ok(()));
    assert!(
        alive(&opened.device, scene),
        "a form no longer in force proves nothing"
    );
    assert_eq!(opened.graphs.form_proved(id, end.form), Ok(()));
    assert!(
        !alive(&opened.device, scene),
        "given back once the new form drew"
    );
    let facts = opened.facts();
    assert_eq!((facts.trial, facts.forms_held), (TrialState::Proved, 1));
}

/// A code taken alone, then other forms, all before the owner takes a graph: the objects of the
/// form whose graph still runs stay until a new one is proved, and it runs without a fault;
/// those of a form whose graph was never taken go at its replacement, so that changes one after
/// another hold no more. Fault seen failing: the graph of the new code, ready, taken for that of a
/// form that never ran, and the objects the old graph still records on destroyed.
#[test]
fn a_code_then_a_form_keep_the_objects_of_the_graph_that_runs() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = Window::on(&opened.device);
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_set(id, window.scene(&opened.log, "old"));
    opened.compile_once();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let scene = first_texture(&opened.image(), 0).unwrap_or_else(|| panic!("the scene"));
    opened.deposit_set(id, window.scene(&opened.log, "new"));
    assert_eq!(opened.serve(0).codes_taken, 1, "its code alone");
    let _: Vec<_> = opened.graphs.take_said().collect();
    let mut held = None;
    for change in 0..4 {
        // Another cell of the window each time: another form, of as many objects.
        let other = Window {
            texture: window.texture,
            version: VersionCell::new(),
        };
        opened.deposit_set(id, other.scene(&opened.log, "other"));
        opened.compile_once();
        assert!(
            alive(&opened.device, scene),
            "change {change}: its graph runs"
        );
        let now = live(&opened.device);
        assert_eq!(*held.get_or_insert(now), now, "change {change}: no leak");
        run_once(&mut me, slot);
    }
    let _ = opened.serve(0);
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert!(
        !said
            .iter()
            .any(|said| matches!(said, crate::graphs::Said::Skipped { .. })),
        "{said:?}"
    );
    // Taken, said in force and proved at once.
    opened.take_into(slot);
    assert!(
        !alive(&opened.device, scene),
        "given back once the new form is proved"
    );
}

/// An output whose arena is its own keeps its heaps from one point of service to the next: no
/// form compiled again at each. Fault seen failing: the heaps of the output made anew at each
/// service, the arena of the device raised, every output compiled again forever.
#[test]
fn an_arena_of_its_own_compiles_once() {
    let mut opened = Opened::named(graphs_per_image(), "one", WINDOW);
    let two = opened.open("two");
    for id in [opened.id, two] {
        opened.deposit_on(id, 1_000);
    }
    assert_eq!(opened.serve(0).compiled, 2);
    for at in 0..3 {
        assert_eq!(opened.serve(0).compiled, 0, "service {at}");
    }
}

/// Withdrawing every contribution stops the form: an empty one replaces it, and the arena no
/// form needs is given back after its wait. A withdrawal on a full queue comes back. Fault seen
/// failing: the last form left running after its contributions went, its arena held.
#[test]
fn withdrawing_every_contribution_stops_the_form() {
    let mut opened = Opened::with(graphs(1));
    let id = opened.id;
    let sink = opened.graphs.sink();
    opened.deposit(1_000);
    assert_eq!(
        sink.withdraw(id, ContributionId(1)),
        Err(ContributionId(1)),
        "the queue is full"
    );
    assert_eq!(opened.serve(0).compiled, 1);
    assert!(opened.takes(id), "its graph draws");
    assert!(sink.withdraw(id, ContributionId(1)).is_ok());
    assert_eq!(opened.serve(0).compiled, 1, "an empty form");
    let passes = opened
        .graphs
        .image(id)
        .map(|image| image.form().passes.len());
    assert_eq!(passes, Some(0));
    // The arena waits for the owner to take the empty graph: the old one still uses it.
    assert_eq!(opened.serve(10_000).arenas_released, 0);
    assert!(opened.takes(id));
    assert_eq!(opened.serve(10).arenas_released, 0);
    assert_eq!(opened.serve(10_000).arenas_released, 1);
}

/// A setting read by each image changes no form; one that changes the shape compiles again.
/// Fault seen failing: every setting compiled every output again.
#[test]
fn a_setting_compiles_again_only_what_it_changes() {
    let mut opened = Opened::new(PLACES);
    opened.deposit_and_compile();
    let mut changed = settings();
    changed.switches.kept = false;
    changed.switches.skip_unchanged = false;
    changed.shrink_after_ns = 7;
    opened.graphs.apply_settings(changed);
    assert_eq!(opened.serve(0).compiled, 0, "read by each image");
    changed.order = OrderMode::Declared;
    opened.graphs.apply_settings(changed);
    assert_eq!(opened.serve(0).compiled, 1, "a change of shape");
}

/// A clear of the window, then an optional glow drawn over it, both stamped `stamp`.
pub(crate) fn with_glow(device: &GpuDevice, log: &Log, stamp: u64) -> PassSet {
    let (mut builder, out) = Window::on(device).builder();
    clear_pass(&mut builder, "clear", out, Clear::stamped(log, stamp));
    let mut pass = builder.pass(name_key("glow"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.optional();
    pass.record(Clear::stamped(log, stamp));
    declared(builder)
}

/// An optional pass switched off stays off in the forms compiled after; switching it again to
/// the same state changes nothing. Fault seen failing: the switch kept in the image of a form, a
/// recompilation switching the pass on again.
#[test]
fn a_pass_switched_off_stays_off_across_forms() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    opened.deposit_set(id, with_glow(&opened.device, &opened.log, 1));
    assert_eq!(opened.serve(0).compiled, 1);
    assert_eq!(opened.graphs.switch(id, name_key("glow"), true), Ok(true));
    assert_eq!(
        opened.graphs.switch(id, name_key("glow"), true),
        Ok(false),
        "nothing to change"
    );
    assert!(matches!(
        opened.graphs.switch(id, name_key("clear"), true),
        Err(crate::RenderGraphError::NotOptional { .. })
    ));
    opened.deposit_set(id, with_glow(&opened.device, &opened.log, 2));
    assert_eq!(opened.serve(0).compiled, 1);
    assert_eq!(
        opened.graphs.switch(id, name_key("glow"), true),
        Ok(false),
        "still off in the new form"
    );
}

/// The passes skipped are said again from zero with a new form. Fault seen failing: the count
/// said of the old form kept, the skips of the new one never said until they passed it.
#[test]
fn the_skips_said_start_again_with_a_new_form() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_set(id, with_glow(&opened.device, &opened.log, 1));
    let _ = opened.serve(0);
    assert_eq!(opened.graphs.switch(id, name_key("glow"), true), Ok(true));
    opened.take_into(slot);
    for _ in 0..3 {
        run_once(&mut me, slot);
    }
    let _ = opened.serve(0);
    let _: Vec<_> = opened.graphs.take_said().collect();
    opened.deposit_set(id, with_glow(&opened.device, &opened.log, 2));
    let _ = opened.serve(0);
    let _: Vec<_> = opened.graphs.take_said().collect();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let _ = opened.serve(0);
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert!(
        said.iter()
            .any(|said| matches!(said, crate::graphs::Said::Skipped { .. })),
        "{said:?}"
    );
}

/// A pass at fault is said at the point of service, counted, and the facts of its output name it
/// and its code, kept once it records again. Fault seen failing: the faults counted and never
/// said, their code lost.
#[test]
fn a_pass_at_fault_is_said_with_its_code() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    let (mut builder, out) = Window::on(&opened.device).builder();
    let fault = Arc::new(core::sync::atomic::AtomicBool::new(true));
    let faults = crate::nodes_tests::Faults {
        fault: Arc::clone(&fault),
    };
    clear_pass(&mut builder, "clear", out, Box::new(faults));
    opened.deposit_set(id, declared(builder));
    let _ = opened.serve(0);
    let _: Vec<_> = opened.graphs.take_said().collect();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let _ = opened.serve(0);
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert!(
        said.contains(&crate::graphs::Said::Skipped {
            output: id,
            passes: 0,
            faults: 1
        }),
        "{said:?}"
    );
    let noted = crate::nodes::PassFault {
        pass: name_key("clear"),
        code: crate::codes::UNKNOWN_RESOURCE,
    };
    fault.store(false, Ordering::Relaxed);
    let _ = opened.serve(0);
    let facts = opened.graphs.output_facts(id);
    assert_eq!(facts.and_then(|facts| facts.last_fault), Some(noted));
}

/// A clear of a window by a pass at fault at each image, declared the same at each call.
pub(crate) fn at_fault(window: TextureId, version: &VersionCell) -> PassSet {
    let (mut builder, out) = fixed_window(window, version.clone());
    let faults = crate::nodes_tests::Faults {
        fault: Arc::new(core::sync::atomic::AtomicBool::new(true)),
    };
    clear_pass(&mut builder, "clear", out, Box::new(faults));
    declared(builder)
}

/// What the images of a form did since the last point of service is said by the point of service
/// that replaces them, for the code of a pass taken alone as for a form compiled again: the passes
/// at fault counted, the last one named. Fault seen failing: the old image replaced before it was
/// read, its fault never said.
#[test]
fn a_fault_of_the_image_replaced_is_said() {
    for code_alone in [true, false] {
        let mut opened = Opened::new(PLACES);
        let id = opened.id;
        let (mut me, slot) = attached_with_slot(&opened.scheduler);
        let version = VersionCell::new();
        let window = target(&opened.device).0;
        opened.deposit_set(id, at_fault(window, &version));
        opened.compile_once();
        opened.take_into(slot);
        run_once(&mut me, slot);
        let _: Vec<_> = opened.graphs.take_said().collect();
        // The same declarations: their code alone is taken. Others: another form.
        opened.deposit_set(
            id,
            if code_alone {
                at_fault(window, &version)
            } else {
                opened.scene(1_000)
            },
        );
        let report = opened.serve(0);
        assert_eq!(
            (report.codes_taken, report.compiled),
            (u32::from(code_alone), u32::from(!code_alone))
        );
        let said: Vec<_> = opened.graphs.take_said().collect();
        assert!(
            said.contains(&crate::graphs::Said::Skipped {
                output: id,
                passes: 0,
                faults: 1
            }),
            "the code alone: {code_alone}: {said:?}"
        );
        let facts = opened.graphs.output_facts(id);
        let noted = crate::nodes::PassFault {
            pass: name_key("clear"),
            code: crate::codes::UNKNOWN_RESOURCE,
        };
        assert_eq!(facts.and_then(|facts| facts.last_fault), Some(noted));
    }
}

/// The images the old graph still runs between the replacement of its form and the taking of the
/// new graph by its owner are said too, each once, and the old image is let go once its graph is
/// gone. Fault seen failing: the old image let go at its replacement, its faults said nowhere.
#[test]
fn a_fault_between_a_replacement_and_its_taking_is_said() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    let window = target(&opened.device).0;
    opened.deposit_set(id, at_fault(window, &VersionCell::new()));
    opened.compile_once();
    opened.take_into(slot);
    opened.deposit(1_000);
    opened.compile_once();
    let _: Vec<_> = opened.graphs.take_said().collect();
    // Replaced, not taken: the owner still runs the old graph.
    run_once(&mut me, slot);
    let faults = |opened: &mut Opened| {
        let _ = opened.serve(0);
        opened
            .graphs
            .take_said()
            .filter(|said| matches!(said, crate::graphs::Said::Skipped { faults: 1, .. }))
            .count()
    };
    assert_eq!(faults(&mut opened), 1);
    let last = opened
        .graphs
        .output_facts(id)
        .and_then(|facts| facts.last_fault);
    assert_eq!(last.map(|fault| fault.pass), Some(name_key("clear")));
    assert_eq!(faults(&mut opened), 0, "said once");
    assert_eq!(opened.graphs.images_leaving(id), 1, "its graph still runs");
    // Run once more, then taken: said at the next point of service, and let go once the scheduler
    // freed the old graph, a task of service the runs of the new one leave behind.
    run_once(&mut me, slot);
    opened.take_into(slot);
    assert_eq!(faults(&mut opened), 1);
    assert!(t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        core::time::Duration::ZERO,
        &mut || {
            run_once(&mut me, slot);
            assert_eq!(faults(&mut opened), 0, "said once");
            opened.graphs.images_leaving(id) == 0
        }
    ));
}

/// A pass that declares more than the whole place of a list is refused with its form, at the
/// point of service, by its name; the images have no form that would lose them all. Fault seen
/// failing: the form made, its pass skipped by the card at every image.
#[test]
fn a_pass_past_the_place_of_a_list_refuses_its_form() {
    /// Fixed (test): the fewest tapes of an image and accesses of a pass the settings take.
    const PLACE: u32 = 16;
    let mut options = t3dd_gpu::DeviceOptions::default();
    options.tapes.tape.tapes_per_image = PLACE;
    options.validate.declared_per_pass = 1;
    let mut opened = Opened::on(&options);
    let reading = |opened: &Opened, read: u32| {
        let (mut builder, out) = Window::on(&opened.device).builder();
        let textures: Vec<_> = (0..read)
            .map(|rank| {
                let written = builder.texture(
                    name_key(&format!("read{rank}")),
                    &whole(TextureFormat::Rgba8Unorm),
                );
                let name = format!("write{rank}");
                clear_pass(&mut builder, &name, written, Clear::stamped(&opened.log, 1));
                written
            })
            .collect();
        let mut pass = builder.pass(name_key("wide"));
        for texture in textures {
            pass.sample(texture, ReadStage::Fragment, None);
        }
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Clear::stamped(&opened.log, 1));
        declared(builder)
    };
    // The target of the pass, and what it reads: one past the place, then the place whole.
    opened.deposit_set(opened.id, reading(&opened, PLACE));
    assert_eq!(opened.serve(0).failed, 1);
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert!(
        said.contains(&crate::graphs::Said::Refused {
            output: opened.id,
            error: crate::RenderGraphError::PassOverDeclared {
                pass: name_key("wide"),
                accesses: PLACE + 1,
                place: PLACE
            }
        }),
        "{said:?}"
    );
    opened.deposit_set(opened.id, reading(&opened, PLACE - 1));
    assert_eq!(opened.serve(0).compiled, 1, "the place whole");
}

/// A use never bound by the recordings of its pass is said once the window of the watch passed.
/// Fault seen failing: `render_graph.unused.window_ms` declared and read by nothing.
#[test]
fn a_use_never_bound_is_said_after_its_window() {
    let mut opened = Opened::new(PLACES);
    opened.deposit(1_000);
    let _ = opened.serve(0);
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    let _: Vec<_> = opened.graphs.take_said().collect();
    let _ = opened.serve(500);
    assert_eq!(unused_said(&mut opened.graphs), 0, "within its window");
    let _ = opened.serve(2_000);
    assert!(
        unused_said(&mut opened.graphs) > 0,
        "the uses the tests' passes never bind"
    );
    let _ = opened.serve(4_000);
    assert_eq!(unused_said(&mut opened.graphs), 0, "said once");
}

/// The end of the module gives back every object and every heap it made: nothing of its account
/// is left on the card. A line of policy forced for a device without an output is refused.
/// Fault seen failing: the state dropped with its forms, its heaps and its neutral texture held
/// by the card for its whole life.
#[test]
fn the_end_of_the_module_gives_everything_back() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let before = live(&device);
    let mut graphs = graphs(PLACES);
    assert!(
        graphs
            .force_policy(
                device
                    .image_access()
                    .unwrap_or_else(|error| panic!("{error}"))
                    .group(),
                crate::graphs::PolicyLine::Cuts(None)
            )
            .is_err(),
        "no output on the device"
    );
    let id = open(&mut graphs, (&scheduler, &device), "window", WINDOW, &log);
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(
        serve_through(&mut graphs, &scheduler.graph_compiler(), 0).compiled,
        1
    );
    let made = live(&device);
    assert!(made > before);
    drop(graphs);
    // The window of the tests is the one object left: it is the owner's, never the graph's.
    assert_eq!(live(&device), before + 1);
}

/// An output is found by its text without a text made: its slot and its generation read from it.
/// Fault seen failing: a text made for each output compared, at each command.
#[test]
fn an_output_is_found_by_its_text() {
    let id = Opened::new(PLACES).id;
    assert!(id.is_text(&id.to_text()));
    for wrong in [
        "", "v", "0", "0v", "x1", "0v99", "99v1", "0v1v1", "+0v1", "00v1", "0v01", " 0v1", "0v+1",
    ] {
        assert!(!id.is_text(wrong) || wrong == id.to_text(), "{wrong}");
    }
}

/// The heaps an arena replaced stay while an output whose new form needs no arena has not taken
/// its graph: its old graph, still in the stage, places its objects in them. Fault seen failing:
/// only the outputs whose new form holds the arena counted, the heaps of the old graph given
/// back under it.
#[test]
fn replaced_heaps_wait_for_every_output_between_two_forms() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).arenas, 1);
    let _ = opened.takes(id);
    assert_eq!(live_heaps(&opened.device), 1);
    // A new form without transients, not taken: the old graph still places its scene.
    opened.deposit_set(id, with_glow(&opened.device, &opened.log, 1));
    assert_eq!(opened.serve(0).compiled, 1);
    assert!(opened.graphs.trim() > 0);
    let _ = opened.serve(0);
    assert_eq!(live_heaps(&opened.device), 1, "kept under the old graph");
    assert!(opened.takes(id));
    let _ = opened.serve(0);
    assert_eq!(
        live_heaps(&opened.device),
        0,
        "given back once the new graph is taken"
    );
}

/// The neutral texture of a device is given its value by a copy, then laid out for a read, under
/// the APIs of layouts; under the others the copy and the wait alone; its neutral buffer is
/// filled with zeros in the same tape. Fault seen failing: a neutral texture made for reads
/// alone, its content undefined, read in a layout it never had; a lost buffer read through the
/// index of a texture.
#[test]
fn the_neutral_objects_are_filled_and_laid_out_for_a_read() {
    let (_scheduler, device) = reference();
    let mut made = crate::graphs::Made::default();
    let objects = crate::graphs::neutral_objects(
        &device,
        test_account(),
        test_name("render_graph.tests.neutral"),
        // Not a multiple of the word of the fill: rounded up.
        250,
        &mut made,
    )
    .unwrap_or_else(|error| panic!("the neutral objects: {error}"));
    assert_ne!(objects.texture_index, objects.buffer_index);
    assert_eq!(
        objects.buffer_bytes, 252,
        "the setting, rounded up to a word"
    );
    assert_eq!(
        device.begin_upload_region(0),
        Ok(t3dd_gpu::RegionOutcome::Opened)
    );
    for (api, layouts) in [
        (t3dd_gpu::ApiFamily::Vulkan, 2),
        (t3dd_gpu::ApiFamily::Metal, 0),
    ] {
        let header = t3dd_gpu::PassHeader {
            accesses: &crate::graphs::neutral_accesses(&objects),
            ..t3dd_gpu::PassHeader::main(0, t3dd_gpu::PassRegion::image(0))
        };
        let tape = device
            .begin_copy(&header)
            .and_then(|mut recorder| {
                let layouts = crate::compile::cuts::has_layouts(api);
                crate::graphs::fill_neutral(&mut recorder, &objects, layouts)?;
                recorder.finish()
            })
            .unwrap_or_else(|error| panic!("the tape: {error}"));
        let copies = tape
            .read()
            .filter(|(opcode, _)| *opcode == t3dd_gpu::Opcode::CopyTexture)
            .count();
        assert_eq!(copies, 1, "{api:?}");
        let fills = tape
            .read()
            .filter(|(opcode, _)| *opcode == t3dd_gpu::Opcode::FillBuffer)
            .count();
        assert_eq!(fills, 1, "{api:?}: the neutral buffer filled");
        let cuts: Vec<t3dd_gpu::SyncCut> = tape
            .read()
            .filter(|(opcode, _)| *opcode == t3dd_gpu::Opcode::Cuts)
            .flat_map(|(_, words)| t3dd_gpu::read_cuts(words))
            .collect();
        let laid = cuts
            .iter()
            .filter(|cut| matches!(cut, t3dd_gpu::SyncCut::Layout { .. }))
            .count();
        assert_eq!(laid, layouts, "{api:?}: {cuts:?}");
        assert!(
            cuts.iter().any(|cut| matches!(
                cut,
                t3dd_gpu::SyncCut::Stages { after_access, .. }
                    if after_access.contains(t3dd_gpu::AccessMask::SHADER_READ)
            )),
            "{api:?}: the shaders wait for the copy"
        );
    }
}

/// `the_first_image_fills_the_neutral_objects_of_its_device` (R1.30): served on the thread of the
/// conductor, where the engine serves its modules and where no work leaves on its own, the neutral
/// objects take their value at the head of the first image; an image lost leaves it to the next;
/// once one ran, neither that output nor another of the device fills them again. Fault seen
/// failing: a submission off the image at the point of service, refused there at each cycle and
/// never said, the content left undefined for good.
#[test]
fn the_first_image_fills_the_neutral_objects_of_its_device() {
    let mut opened = Opened::new(PLACES);
    let conductor = opened
        .scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("the conductor: {error}"));
    let second = opened.open("beside");
    opened.deposit(1_000);
    opened.deposit_on(second, 1_000);
    assert_eq!(opened.serve(0).compiled, 2);
    let first = opened.image();
    let beside = opened
        .image_held(second)
        .unwrap_or_else(|| panic!("a form of the second output"));
    let fills = |image: &OutputImage, runs: bool| {
        crate::graphs::open_upload_regions(&opened.device);
        assert_eq!(image.plan(None), t3dd_tasks::ExclusiveOutcome::Continue);
        let head = image.head_opcodes();
        let facts = image.facts();
        for block in 0..image.unit_count() {
            image.record(block, Some(&opened.device), facts);
        }
        assert_eq!(image.gather(), t3dd_tasks::ExclusiveOutcome::Continue);
        if runs {
            image.played_out();
        }
        [t3dd_gpu::Opcode::CopyTexture, t3dd_gpu::Opcode::FillBuffer]
            .map(|wanted| head.iter().filter(|opcode| **opcode == wanted).count())
    };
    assert_eq!(fills(&first, false), [1, 1], "the first image");
    assert_eq!(fills(&first, true), [1, 1], "the image before never left");
    assert_eq!(fills(&first, true), [0, 0], "one ran");
    assert_eq!(fills(&beside, true), [0, 0], "another output of the device");
    drop(conductor);
}

/// The window of the watch of a pass begins at its first recording, not at its form: a pass
/// recorded long after its form is not said at once. Fault seen failing: the window counted from
/// the form, a pass said unbound at its first recording.
#[test]
fn the_window_of_an_unbound_use_begins_at_its_first_recording() {
    let mut opened = Opened::new(PLACES);
    opened.deposit(1_000);
    let _ = opened.serve(0);
    let _ = opened.serve(5_000);
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    let _ = unused_said(&mut opened.graphs);
    let _ = opened.serve(5_100);
    assert_eq!(unused_said(&mut opened.graphs), 0, "its window begins now");
    let _ = opened.serve(6_200);
    assert!(
        unused_said(&mut opened.graphs) > 0,
        "said once its window passed"
    );
}

/// An output whose arena is one per image in flight makes a set of heaps and an object of each
/// transient per region of the upload ring: the image of one region never waits for the image
/// of another. Fault seen
/// failing: one arena for the output, the transients of two images in flight on the same bytes.
#[test]
fn an_arena_per_image_in_flight_makes_each_case_its_objects() {
    let mut opened = Opened::two_images();
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    assert_eq!(
        live_heaps(&opened.device),
        usize::try_from(opened.device.upload_ring().regions()).unwrap_or(0),
        "one set of heaps per region of the upload ring"
    );
    let image = opened.image();
    let scene = |case| first_texture(&image, case);
    assert!(scene(0).is_some());
    assert_ne!(scene(0), scene(1), "each case its scene");
}

/// The guard band of the reprojection enlarges the extent rendered on each side of each axis:
/// the capacity of the form holds it. Fault seen failing: the band ignored, the image rendered at
/// the extent of the surface, nothing for the reprojection to rotate in.
#[test]
fn guard_band_enlarges_the_rendered_extent() {
    let mut opened = Opened::around(graphs(PLACES), |graphs, (scheduler, device), log| {
        let desc = OutputDesc {
            guard_band_permille: 100,
            ..output_desc(scheduler, device, "window", [100, 50])
        };
        open_desc(graphs, desc, hooks(log))
    });
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    assert_eq!(crate::output::rendered_extent([100, 50], 100), [120, 60]);
    let capacity = opened.capacity();
    assert!(capacity[0] >= 120 && capacity[1] >= 60, "{capacity:?}");
}

/// The times the passes of the tests said they recorded in `log`.
fn records(log: &Log) -> usize {
    log.lock()
        .map(|said| said.iter().filter(|what| **what == "record").count())
        .unwrap_or_default()
}

/// Empties `log`.
fn forget(log: &Log) {
    if let Ok(mut said) = log.lock() {
        said.clear();
    }
}

/// A new form records everything at its first image: the kept tapes of the form before do not
/// survive it. Fault seen failing: the kept tapes of the old form taken back by the new one,
/// naming its objects gone.
#[test]
fn kept_tapes_do_not_survive_a_new_form() {
    let mut opened = Opened::new(PLACES);
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit(1_000);
    let _ = opened.serve(0);
    opened.take_into(slot);
    run_once(&mut me, slot);
    forget(&opened.log);
    run_once(&mut me, slot);
    assert_eq!(records(&opened.log), 0, "the old form takes its tapes back");
    opened.deposit(1_000);
    let _ = opened.serve(0);
    opened.take_into(slot);
    forget(&opened.log);
    run_once(&mut me, slot);
    assert_eq!(records(&opened.log), 2, "the new form records both passes");
}

/// A pass that binds the token of another pass of its own contribution gets the neutral index,
/// counted: a resource it did not declare cannot be bound. Fault seen failing: the token of the
/// pass before resolved by its rank of use alone.
#[test]
fn undeclared_resource_cannot_be_bound() {
    let mut opened = Opened::sized(PLACES, [8, 8]);
    let window = Window::on(&opened.device);
    let (mut builder, out) = window.builder();
    let block = builder.image_block(name_key("block"), 16);
    let foreign = foreign_token(&mut builder, out, &opened.log);
    let seen = Arc::new(Seen::default());
    let mut pass = builder.pass(name_key("second"));
    let own = pass
        .color(out, LoadAction::Load, StoreAction::Store)
        .token();
    pass.record(Box::new(Foreign {
        foreign,
        block,
        own,
        seen: Arc::clone(&seen),
    }));
    opened.deposit_set(opened.id, declared(builder));
    opened.compile_once();
    let (mut me, slot) = opened.install_ready();
    let image = opened.image();
    run_once(&mut me, slot);
    assert_eq!(
        seen.foreign_index.load(Ordering::Relaxed),
        u64::from(image.neutral().texture_index.0)
    );
    assert_eq!(image.counts.tokens_refused.load(Ordering::Relaxed), 1);
    assert_eq!(
        own_texture(&seen),
        Some(window.texture),
        "its own token names the window"
    );
}

/// A use a pass never binds is said once its window passed, never removed, and a use kept even
/// when the reflection proves it unused is shown so by the commands. Fault seen failing: a use
/// never bound removed from the form on the observation alone; `keep_declared` read by nothing.
#[test]
fn declared_unused_is_reported_not_removed() {
    let mut opened = Opened::sized(PLACES, [8, 8]);
    let (mut builder, out) = Window::on(&opened.device).builder();
    let data = builder.buffer(
        name_key("data"),
        &crate::declare::DeclaredBufferDesc { bytes: 256 },
    );
    let mut pass = builder.pass(name_key("fill"));
    let token = pass.storage_write_buffer(data, ReadStage::Compute).token();
    pass.keep_declared(token);
    pass.record(Clear::of(&opened.log));
    let mut pass = builder.pass(name_key("draw"));
    pass.storage_read_buffer(data, ReadStage::Fragment);
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Clear::of(&opened.log));
    opened.deposit_set(opened.id, declared(builder));
    let _ = opened.serve(0);
    let (mut me, slot) = opened.install_ready();
    let image = opened.image();
    let form = image.form();
    let fill = position(form, "fill");
    let texts: Vec<String> = form
        .uses_at(fill)
        .iter()
        .map(|used| crate::commands::use_text(form, used))
        .collect();
    assert_eq!(texts, ["data:General:kept"]);
    run_once(&mut me, slot);
    let _ = opened.serve(100);
    let _ = opened.serve(2_000);
    assert_eq!(
        unused_said(&mut opened.graphs),
        2,
        "the buffer neither pass binds, said"
    );
    assert_eq!(
        image.form().uses_at(fill).len(),
        1,
        "said only: the observation removes nothing"
    );
}

/// What a pass saw at each image it recorded: the region of the image and the object of its
/// token.
type Sightings = Arc<std::sync::Mutex<Vec<(u32, Option<TextureId>)>>>;

/// A pass that notes the region of each image it records and the texture of its token.
struct Sees {
    token: UseToken,
    seen: Sightings,
}

impl PassRecord for Sees {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push((ctx.facts().region(), ctx.texture(self.token)));
        }
        Ok(())
    }
}

/// The scene of `contribution`, its drawing noting in `seen` the region of each image and the
/// scene it drew into.
fn seen_scene(device: &GpuDevice, log: &Log, seen: &Sightings) -> PassSet {
    let (mut builder, out) = Window::on(device).builder();
    let scene = scene_texture(&mut builder, 1_000);
    let mut pass = builder.pass(name_key("draw"));
    let token = pass
        .color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.record(Box::new(Sees {
        token,
        seen: Arc::clone(seen),
    }));
    copy_pass(&mut builder, "show", scene, out, Clear::of(log));
    declared(builder)
}

/// Two outputs on one device, each of one image in flight, their transients in an arena per
/// image in flight: an image draws into the scene of the region the device gave it, one per
/// region, never the scene of another region, which an image of the output may still use. Fault
/// seen failing: the case of an image taken as its number modulo the images in flight of its
/// output, one scene for every image of the output, whatever region the device gave it.
#[test]
fn an_arena_per_image_follows_the_region_of_the_image() {
    let mut opened = Opened::named(graphs_per_image(), "one", WINDOW);
    let regions = opened.device.upload_ring().regions();
    assert!(regions > 1, "the device has {regions} regions");
    let seen: Sightings = Arc::default();
    let one = opened.id;
    let two = opened.open("two");
    opened.deposit_set(one, seen_scene(&opened.device, &opened.log, &seen));
    opened.deposit_on(two, 1_000);
    assert_eq!(opened.serve(0).compiled, 2);
    let mut me = attach(&opened.scheduler);
    let graph_one = opened.ready(one);
    let slot_one = install(&opened.scheduler, graph_one);
    let graph_two = opened.ready(two);
    let slot_two = install(&opened.scheduler, graph_two);
    // The two in turn: the claims of the device alternate, the images of the first output take
    // every region.
    let turns = usize::try_from(regions).unwrap_or(0) * 2;
    for _ in 0..turns {
        run_once(&mut me, slot_one);
        run_once(&mut me, slot_two);
    }
    let seen = seen.lock().map(|seen| seen.clone()).unwrap_or_default();
    assert_eq!(seen.len(), turns);
    let mut scenes: Vec<(u32, Option<TextureId>)> = seen.clone();
    scenes.sort_by_key(|&(region, _)| region);
    scenes.dedup();
    assert_eq!(
        scenes.len(),
        usize::try_from(regions).unwrap_or(0),
        "one scene per region, the same at each image of it: {seen:?}"
    );
    for pair in scenes.windows(2) {
        if let [(_, first), (_, second)] = pair {
            assert_ne!(first, second, "each region its scene: {seen:?}");
        }
    }
}

/// One image of `image` played node by node: the objects its tapes give bytes to by a cut of
/// alias, read before the gathering submits them. The image leaves for the card.
fn aliases(image: &OutputImage, device: &GpuDevice) -> Vec<t3dd_gpu::DeviceObject> {
    let aliases = aliases_of_a_lost_image(image, device);
    image.played_out();
    aliases
}

/// The same, of an image lost once gathered.
fn aliases_of_a_lost_image(image: &OutputImage, device: &GpuDevice) -> Vec<t3dd_gpu::DeviceObject> {
    crate::graphs::open_upload_regions(device);
    assert_eq!(image.plan(None), t3dd_tasks::ExclusiveOutcome::Continue);
    let facts = image.facts();
    let units = image.unit_count();
    let mut aliases = Vec::new();
    for block in 0..units {
        image.record(block, Some(device), facts);
        aliases.extend(
            image
                .tape_cuts(block)
                .into_iter()
                .filter_map(|cut| match cut {
                    t3dd_gpu::SyncCut::Alias { after, .. } => Some(after),
                    _ => None,
                }),
        );
    }
    assert_eq!(image.gather(), t3dd_tasks::ExclusiveOutcome::Continue);
    aliases
}

/// A new form placed in the heaps of its output's form before takes their bytes over: at the
/// first image of each region, its transient carries a cut of alias, which the images after do
/// not repeat; an image lost once gathered took nothing over. Fault seen failing: a transient alone
/// in its bytes left without a cut of alias at the first image of a new form, its bytes those of an
/// object of the form before; the taking over held for done at the gathering of an image lost.
#[test]
fn a_new_form_on_the_heaps_of_the_one_before_takes_them_over() {
    let mut opened = Opened::with(graphs_per_image());
    let id = opened.id;
    let regions = usize::try_from(opened.device.upload_ring().regions()).unwrap_or(0);
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    let first = opened.image();
    for region in 0..regions {
        assert!(
            aliases(&first, &opened.device).is_empty(),
            "a first form on heaps of its own: nothing to take over, region {region}"
        );
    }
    let heaps = live_heaps(&opened.device);
    // A smaller scene: the heaps in place hold it.
    opened.deposit(500);
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    let _ = opened.serve(0);
    assert_eq!(live_heaps(&opened.device), heaps, "the heaps in place kept");
    let second = opened.image();
    for region in 0..regions {
        let taken = aliases_of_a_lost_image(&second, &opened.device);
        assert_eq!(taken.len(), 1, "an image lost, region {region}");
    }
    for region in 0..regions {
        let taken = aliases(&second, &opened.device);
        assert_eq!(
            taken.len(),
            1,
            "the scene takes the bytes of region {region} over"
        );
    }
    for region in 0..regions {
        assert!(
            aliases(&second, &opened.device).is_empty(),
            "taken over once, region {region}"
        );
    }
}

/// The heaps of every case of an arena per image in flight are given back: those of a form
/// replaced by a larger one once its owner took the new graph, and those in place when the
/// output closes. Fault seen failing: the heaps of the first case alone given back, the others
/// held for the life of the module.
#[test]
fn the_heaps_of_every_case_are_given_back() {
    let mut opened = Opened::named(graphs_per_image(), "window", [128, 128]);
    let id = opened.id;
    let regions = usize::try_from(opened.device.upload_ring().regions()).unwrap_or(0);
    opened.deposit(500);
    assert_eq!(opened.serve(0).compiled, 1);
    assert!(opened.takes(id));
    assert_eq!(live_heaps(&opened.device), regions, "one set per region");
    // A larger scene: a set of larger heaps per region, those before given back once the new
    // graph is taken.
    opened.deposit(2_000);
    assert_eq!(opened.serve(0).compiled, 1);
    assert_eq!(
        live_heaps(&opened.device),
        regions * 2,
        "the old graph still runs"
    );
    assert!(opened.takes(id));
    assert_eq!(
        live_heaps(&opened.device),
        regions,
        "the heaps replaced, every case"
    );
    assert!(opened.graphs.close_output(id).is_ok());
    assert_eq!(
        live_heaps(&opened.device),
        0,
        "every case given back at the closing"
    );
}

/// The shape key is the content hash of the words of the shape, computed once per change of
/// them: a point of service where nothing changed compares the words and hashes nothing. Fault
/// seen failing: the content hash computed at every point of service of every output, and
/// compared in place of the words.
#[test]
fn the_shape_key_is_hashed_only_when_its_words_change() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    assert_eq!(opened.graphs.shape_key(id), None, "nothing tried yet");
    opened.deposit_and_compile();
    assert_eq!(opened.graphs.shape_hashes, 1);
    let key = opened.graphs.shape_key(id);
    assert!(key.is_some());
    for at in 1..4 {
        assert_eq!(opened.serve(at).compiled, 0, "service {at}");
    }
    assert_eq!(
        opened.graphs.shape_hashes, 1,
        "nothing changed, nothing hashed"
    );
    assert_eq!(opened.graphs.shape_key(id), key);
    let mut changed = settings();
    changed.order = OrderMode::Declared;
    opened.graphs.apply_settings(changed);
    assert_eq!(opened.serve(10).compiled, 1);
    assert_eq!(opened.graphs.shape_hashes, 2, "hashed once for the change");
    assert_ne!(opened.graphs.shape_key(id), key);
}

/// A scene drawn into a transient with a clear of a window of two images in flight, imported one
/// texture per image, then copied into it: both passes have a cycle of two.
fn varying_scene(device: &GpuDevice, log: &Log, permille: u32) -> PassSet {
    let (mut builder, out) = into_window(ImportedTexture::Varying(vec![
        target(device).0,
        target(device).0,
    ]));
    let scene = scene_texture(&mut builder, permille);
    // The scene drawn first by a pass of a cycle of two: it also clears the window.
    let mut pass = builder.pass(name_key("draw"));
    pass.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Clear::of(log));
    copy_pass(&mut builder, "show", scene, out, Clear::of(log));
    declared(builder)
}

/// A pass whose cycle is longer than one takes the heaps over once per region, whatever case of
/// its cycle the image of the region takes: the objects follow the region alone. Fault seen
/// failing: one flag of taking over per case of the cycle times the regions, the cases no image
/// visits never cleared, the takings over repeated past the first image of each region, and the
/// gathering sweeping every pass at every image.
#[test]
fn a_new_form_takes_the_heaps_over_once_per_region_whatever_its_cycle() {
    let mut opened = Opened::two_images();
    let id = opened.id;
    let regions = usize::try_from(opened.device.upload_ring().regions()).unwrap_or(0);
    opened.deposit_set(id, varying_scene(&opened.device, &opened.log, 1_000));
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    opened.deposit_set(id, varying_scene(&opened.device, &opened.log, 500));
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    let second = opened.image();
    for region in 0..regions {
        assert_eq!(
            aliases(&second, &opened.device).len(),
            1,
            "the scene takes the bytes of region {region} over"
        );
    }
    for image in 0..regions * 2 {
        assert!(
            aliases(&second, &opened.device).is_empty(),
            "taken over once per region, image {image}"
        );
    }
}

/// A pass that says `word` at each recording.
struct Says(Log, &'static str);

impl PassRecord for Says {
    fn stamp(&self, _image: &crate::record::ImageFacts) -> crate::record::Stamp {
        crate::record::Stamp(1)
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        crate::nodes_tests::note(&self.0, self.1);
        Ok(())
    }
}

/// The words the code of the passes said since the log was last read, the log emptied.
fn said(log: &Log) -> Vec<&'static str> {
    log.lock()
        .map(|mut said| {
            let words = said
                .iter()
                .copied()
                .filter(|word| *word != "head" && *word != "lock" && *word != "notice")
                .collect();
            said.clear();
            words
        })
        .unwrap_or_default()
}

/// A contribution deposited again with the same declarations compiles nothing, keeps the form,
/// its objects and its placement, and takes the new code of its passes: it is the new code that
/// records, at once, and its tape is the one taken back after; the tape of the old code is never
/// replayed. One whose declarations differ (another cell of version) compiles. Fault seen
/// failing: the shape key made of the number of the deposit, every deposit compiling the output
/// again; then, the declarations alone compared, the old code of the form in place left running,
/// an image wrong without a sign.
#[test]
fn the_same_contribution_deposited_again_keeps_its_form_and_takes_its_code() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = Window::on(&opened.device);
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_set(id, window.clear(&opened.log, "old"));
    assert_eq!(opened.serve(0).compiled, 1);
    opened.take_into(slot);
    run_once(&mut me, slot);
    run_once(&mut me, slot);
    assert_eq!(
        said(&opened.log),
        ["old"],
        "recorded once, then its tape taken back"
    );
    let key = opened.graphs.shape_key(id);
    let live_before = live(&opened.device);
    opened.deposit_set(id, window.clear(&opened.log, "new"));
    let report = opened.serve(1);
    assert_eq!(
        (report.compiled, report.codes_taken),
        (0, 1),
        "the same declarations"
    );
    assert_eq!(opened.graphs.shape_key(id), key);
    assert_eq!(live(&opened.device), live_before, "nothing made");
    opened.take_into(slot);
    run_once(&mut me, slot);
    run_once(&mut me, slot);
    assert_eq!(
        said(&opened.log),
        ["new"],
        "the new code records, its tape taken back after"
    );
    let other_cell = Window {
        texture: window.texture,
        version: VersionCell::new(),
    };
    opened.deposit_set(id, other_cell.clear(&opened.log, "new"));
    assert_eq!(opened.serve(2).compiled, 1, "another cell");
}

/// A form A in place, a contribution B refused, then B deposited again with another code: B is
/// tried again and refused again, and its code never goes into the form of A, compiled from
/// other declarations; no code is said taken. Fault seen failing: the try of B kept as tried, B
/// deposited again taken for the declarations of the form in place, its code grafted onto the
/// passes of A of the same names — an image wrong without a sign.
#[test]
fn a_refused_contribution_deposited_again_is_never_grafted_onto_the_form_in_place() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = Window::on(&opened.device);
    opened.deposit_set(id, window.clear(&opened.log, "a"));
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    opened.deposit_set(id, window.refused_clear(&opened.log, "b"));
    assert_eq!(opened.serve(1).failed, 1, "B refused");
    opened.deposit_set(id, window.refused_clear(&opened.log, "c"));
    let report = opened.serve(2);
    assert_eq!(
        (report.codes_taken, report.failed),
        (0, 1),
        "B tried again and refused again, nothing grafted"
    );
    assert!(!opened.takes(id), "no new graph of A");
}

/// The footprints of the tests, held while `gate` is shut by the compilation that asks them, the
/// thread that asks noted: a compilation that lasts as long as the test wants.
struct HeldFootprints {
    gate: Arc<AtomicBool>,
    entered: Arc<AtomicBool>,
    thread: Arc<std::sync::Mutex<Option<std::thread::ThreadId>>>,
}

impl FootprintSource for HeldFootprints {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        if !self.gate.load(Ordering::Acquire) {
            if let Ok(mut thread) = self.thread.lock() {
                *thread = Some(std::thread::current().id());
            }
            self.entered.store(true, Ordering::Release);
            t3dd_base::test_support::held_until(&self.gate);
        }
        Generous.footprint(shape)
    }
}

/// The traits of the last work posted to `poster`.
fn last_traits(poster: &FakePoster) -> t3dd_module::JobTraits {
    poster
        .posted
        .last()
        .map(|posted| posted.traits)
        .unwrap_or_else(|| panic!("a work posted"))
}

/// The ticket of the last work posted to `poster`.
fn last_ticket(poster: &FakePoster) -> BackgroundTicket {
    poster
        .posted
        .last()
        .map(|posted| posted.ticket)
        .unwrap_or_else(|| panic!("a work posted"))
}

/// A compilation that lasts leaves the image running with the form in place: the point of
/// service posts it and makes no form; it runs on another thread, held in its middle; images
/// leave meanwhile with the old form, its objects held; once it ends, the new graph is ready.
/// Fault seen failing: the compilation made in `serve` (a form compiled, nothing posted, on the
/// thread of the point of service).
#[test]
fn compilation_never_stalls_the_image() {
    let gate = Arc::new(AtomicBool::new(true));
    let footprints = HeldFootprints {
        gate: Arc::clone(&gate),
        entered: Arc::default(),
        thread: Arc::default(),
    };
    let (entered, thread) = (
        Arc::clone(&footprints.entered),
        Arc::clone(&footprints.thread),
    );
    let mut opened = Opened::with(graphs_with(Arc::new(footprints)));
    let id = opened.id;
    opened.deposit_and_compile();
    let (mut me, slot) = opened.install_ready();
    let old = opened.image();
    run_once(&mut me, slot);
    gate.store(false, Ordering::Release);
    let lifted = t3dd_base::test_support::Lift::releasing(&gate);
    opened.deposit(500);
    let mut poster = FakePoster::default();
    let report = opened.post(0, &mut poster);
    assert_eq!((report.compiled, report.posted), (0, 1), "posted, not made");
    let ticket = last_ticket(&poster);
    let mut work = taken(&mut poster, ticket);
    let compiling = std::thread::spawn(move || {
        work.run(false);
        work
    });
    assert!(t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_RUN_LIMIT,
        t3dd_base::test_support::TEST_PAUSE,
        &mut || entered.load(Ordering::Acquire),
    ));
    // The compilation held: the images leave with the old form, and the point of service posts
    // nothing more.
    for _ in 0..3 {
        run_once(&mut me, slot);
    }
    assert_eq!(opened.post(0, &mut poster).posted, 0);
    assert!(!opened.takes(id), "no form before its end");
    let read = |counter: &core::sync::atomic::AtomicU64| counter.load(Ordering::Relaxed);
    assert_eq!(read(&old.counts.images), 4);
    assert_eq!(read(&old.counts.images_lost), 0);
    let held = old.bound().case(0, 0).is_some_and(|case| {
        case.bound.iter().all(|bound| match bound {
            Bound::Texture { texture, .. } => opened
                .device
                .resource(t3dd_gpu::DeviceObject::Texture(*texture))
                .is_none_or(|entry| !entry.retiring),
            Bound::Buffer { .. } => true,
        })
    });
    assert!(held, "the objects of the old form held");
    drop(lifted);
    let work = compiling
        .join()
        .unwrap_or_else(|_| panic!("the compilation ended"));
    let report =
        opened
            .graphs
            .compile_ended(ticket, CompileEnd::Finished(work), &opened.compiler, 0);
    assert_eq!(report.compiled, 1);
    assert!(opened.takes(id), "the new graph ready");
    let compiled_on = thread.lock().ok().and_then(|thread| *thread);
    assert!(compiled_on.is_some());
    assert_ne!(
        compiled_on,
        Some(std::thread::current().id()),
        "compiled off the thread of the point of service"
    );
}

/// Three demands during a flight post nothing more: one work in flight, the last demand waiting
/// for its end. Fault seen failing: a post per demand, three works in flight for one output.
#[test]
fn at_most_one_compilation_in_flight_per_output() {
    let mut opened = Opened::new(8);
    let id = opened.id;
    let mut poster = FakePoster::default();
    opened.deposit(1_000);
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    poster.start(last_ticket(&poster));
    for permille in [500, 600, 700] {
        opened.deposit(permille);
        assert_eq!(opened.post(0, &mut poster).posted, 0, "{permille}");
    }
    assert_eq!(poster.asked, 1, "one post");
    assert_eq!(poster.cancels.len(), 1, "its cancel at rest asked once");
    let facts = opened
        .graphs
        .compilation(id, 0)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.state, crate::graphs::CompilationState::InFlight);
    assert!(facts.waiting.is_some(), "the last demand waits");
    // Its end: the demand waiting is posted at the point of service that follows.
    let _ = opened.end(
        &mut poster,
        facts.ticket.unwrap_or_else(|| panic!("a ticket")),
        0,
    );
    assert_eq!(opened.post(0, &mut poster).posted, 1);
}

/// A new demand cancels by its ticket a compilation that has not begun: its form never comes into
/// place, and the new demand is posted. Fault seen failing: the cancel of another ticket; the work
/// before runs and its form comes into place.
#[test]
fn a_new_demand_cancels_an_idle_compilation_by_its_ticket() {
    let mut opened = Opened::new(8);
    let mut poster = FakePoster::default();
    opened.deposit(1_000);
    let _ = opened.post(0, &mut poster);
    let first = last_ticket(&poster);
    opened.deposit(500);
    let _ = opened.post(0, &mut poster);
    assert_eq!(poster.cancels, [first], "cancelled by its own ticket");
    assert!(
        poster.posted.is_empty(),
        "the work before taken by its cancel"
    );
    let (ticket, work) = poster
        .cancelled
        .pop()
        .unwrap_or_else(|| panic!("the work cancelled"));
    let report =
        opened
            .graphs
            .compile_ended(ticket, CompileEnd::Cancelled(work), &opened.compiler, 0);
    assert_eq!(report.compiled, 0);
    assert!(
        opened.graphs.image(opened.id).is_none(),
        "the form cancelled never in place"
    );
    // The point of service the end calls posts the last demand.
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    let report = opened.end_last(&mut poster, 0);
    assert_eq!(report.compiled, 1);
    let facts = opened.facts();
    assert_eq!(
        (facts.compilations_posted, facts.compilations_cancelled),
        (2, 1)
    );
}

/// A compilation cancelled by the module is dropped: what it found never comes into place, the
/// form in place stays, and its copy of the source of the footprints is let go with it. Fault seen
/// failing: `Cancelled` taken as `Finished`; the form of the work cancelled comes into place.
#[test]
fn a_cancelled_compilation_gives_back_its_work_and_keeps_the_form() {
    let footprints: Arc<dyn FootprintSource + Send + Sync> = Arc::new(Generous);
    let mut opened = Opened::with(graphs_with(Arc::clone(&footprints)));
    let id = opened.id;
    opened.deposit_and_compile();
    let _ = opened.takes(id);
    let before = opened.image_held(id);
    let mut poster = FakePoster::default();
    opened.deposit(500);
    let _ = opened.post(0, &mut poster);
    opened.deposit(700);
    let _ = opened.post(0, &mut poster);
    let (ticket, mut work) = poster
        .cancelled
        .pop()
        .unwrap_or_else(|| panic!("the work cancelled"));
    // Even a result found in a work cancelled is never used.
    work.run(false);
    assert_eq!(
        Arc::strong_count(&footprints),
        3,
        "the test, the module, the work"
    );
    let report =
        opened
            .graphs
            .compile_ended(ticket, CompileEnd::Cancelled(work), &opened.compiler, 0);
    assert_eq!(report.compiled, 0);
    assert!(opened.same_image(id, before.as_ref()));
    assert!(!opened.takes(id));
    drop(poster);
    assert_eq!(Arc::strong_count(&footprints), 2, "the works let go");
}

/// A compilation cancelled by `module.background.cancel` keeps the form in place and is not
/// posted again of itself; a new demand posts it. Fault seen failing: the work cancelled by the
/// command posted again at once.
#[test]
fn a_cancel_by_command_keeps_the_form_until_a_new_demand() {
    let mut opened = Opened::new(8);
    let id = opened.id;
    opened.deposit_and_compile();
    let before = opened.image_held(id);
    let mut poster = FakePoster::default();
    opened.deposit(500);
    let _ = opened.post(0, &mut poster);
    let ticket = last_ticket(&poster);
    let work = taken(&mut poster, ticket);
    let _ = opened
        .graphs
        .compile_ended(ticket, CompileEnd::Cancelled(work), &opened.compiler, 0);
    for at in 1..=5 {
        assert_eq!(opened.post(at, &mut poster).posted, 0, "service {at}");
    }
    assert_eq!(poster.asked, 1, "never posted again of itself");
    assert!(opened.same_image(id, before.as_ref()));
    opened.deposit(500);
    assert_eq!(opened.post(6, &mut poster).posted, 1, "a new demand");
}

/// An interrupted compilation keeps the form in place; its words are not posted again of
/// themselves, but a contribution deposited — even of equal declarations — posts them, and any
/// demand of other words posts at once; a demand that came during the flight is posted at its
/// end. Faults seen failing: the words posted again at `Interrupted`; every demand blocked after
/// it.
#[test]
fn an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand() {
    let mut opened = Opened::new(8);
    let id = opened.id;
    opened.deposit_and_compile();
    let before = opened.image_held(id);
    let mut poster = FakePoster::default();
    opened.deposit(500);
    let _ = opened.post(0, &mut poster);
    let ticket = last_ticket(&poster);
    opened.interrupt(&mut poster, ticket, 0);
    for at in 1..=10 {
        assert_eq!(opened.post(at, &mut poster).posted, 0, "service {at}");
    }
    assert!(opened.same_image(id, before.as_ref()));
    // The same declarations deposited again: posted.
    opened.deposit(500);
    assert_eq!(opened.post(11, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    opened.interrupt(&mut poster, ticket, 11);
    // An extent past the capacity: other words, posted at once.
    let extent = opened.extent();
    extent.write([64, 64]);
    assert_eq!(opened.post(12, &mut poster).posted, 1);
    // A demand during the flight, of other words: posted at the end interrupted.
    let ticket = last_ticket(&poster);
    poster.start(ticket);
    extent.write([128, 128]);
    assert_eq!(opened.post(13, &mut poster).posted, 0);
    opened.interrupt(&mut poster, ticket, 13);
    assert_eq!(opened.post(13, &mut poster).posted, 1);
    assert_eq!(opened.facts().compilations_interrupted, 3);
}

/// A new demand at each point of service, each compilation lasting three of them: the work
/// begun goes to its end and its form comes into place, the last demand posted after it. Fault
/// seen failing: the cancel of a work begun; no form comes in thirty points of service.
#[test]
fn steady_demands_never_starve_the_form() {
    const SERVICES: u32 = 30;
    const LASTS: u32 = 3;
    let mut opened = Opened::new(8);
    let mut poster = FakePoster::default();
    let mut posted_at = 0;
    let mut forms = 0;
    for service in 0..SERVICES {
        let now = u64::from(service);
        opened.deposit(100 + service * 10);
        if opened.post(now, &mut poster).posted > 0 {
            posted_at = service;
            // Its step begins at once.
            poster.start(last_ticket(&poster));
        }
        if let Some(flight) = poster.posted.last().map(|posted| posted.ticket)
            && service == posted_at + LASTS
        {
            forms += opened.end(&mut poster, flight, now).compiled;
            if opened.post(now, &mut poster).posted > 0 {
                posted_at = service;
                poster.start(last_ticket(&poster));
            }
        }
    }
    assert!(forms >= 7, "{forms} forms in {SERVICES} points of service");
}

/// The priority follows what a person sees: a new output, an extent past the capacity, a
/// contribution changed, a setting of shape give `Interactive`; the capacity given back after its
/// wait gives `Normal`; both causes in one demand give `Interactive`. Fault seen failing: every
/// demand `Normal`.
#[test]
fn compile_priority_follows_what_the_person_sees() {
    use t3dd_module::JobPriority::{Interactive, Normal};
    let mut opened = Opened::sized(8, [200, 200]);
    let mut poster = FakePoster::default();
    let mut posted = |opened: &mut Opened, now: u64| {
        assert_eq!(opened.post(now, &mut poster).posted, 1);
        let priority = last_traits(&poster).priority;
        let _ = opened.end_last(&mut poster, now);
        priority
    };
    opened.deposit(1_000);
    assert_eq!(posted(&mut opened, 0), Interactive, "a new output");
    let extent = opened.extent();
    extent.write([400, 400]);
    assert_eq!(posted(&mut opened, 0), Interactive, "past the capacity");
    opened.deposit(500);
    assert_eq!(
        posted(&mut opened, 0),
        Interactive,
        "a contribution changed"
    );
    opened.graphs.apply_settings(GraphSettings {
        order: OrderMode::Declared,
        ..settings()
    });
    assert_eq!(posted(&mut opened, 0), Interactive, "a setting of shape");
    extent.write([64, 64]);
    let mut idle = FakePoster::default();
    assert_eq!(opened.post(10, &mut idle).posted, 0, "its wait");
    assert_eq!(
        posted(&mut opened, 2_000),
        Normal,
        "the capacity given back"
    );
    extent.write([16, 16]);
    assert_eq!(opened.post(3_000, &mut idle).posted, 0, "its wait");
    opened.deposit(700);
    assert_eq!(posted(&mut opened, 5_000), Interactive, "two causes");
}

/// Every case of the module taken while one of its works is in flight: no delay is armed and no
/// post is tried before an end; the demand is posted at the point of service that follows the
/// end. Fault seen failing: a delay armed while a work is in flight, a post tried at each point of
/// service.
#[test]
fn a_busy_module_posts_again_at_its_next_service() {
    let mut opened = Opened::named(graphs(8), "first", WINDOW);
    let second = opened.open("second");
    let mut poster = FakePoster::default();
    opened.deposit(1_000);
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    let flight = last_ticket(&poster);
    poster.refuse = Some(t3dd_module::codes::BACKGROUND_BUSY);
    opened.deposit_on(second, 1_000);
    assert_eq!(opened.post(1, &mut poster).posted, 0);
    assert_eq!(poster.asked, 2);
    assert_eq!(
        opened.graphs.next_due(),
        None,
        "no delay while a work is in flight"
    );
    for at in 2..=5 {
        let _ = opened.post(at, &mut poster);
    }
    assert_eq!(poster.asked, 2, "no post tried before an end");
    poster.refuse = None;
    let _ = opened.end(&mut poster, flight, 6);
    assert_eq!(opened.post(6, &mut poster).posted, 1);
    let facts = opened
        .graphs
        .output_facts(second)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.compilations_refused_to_post, 1);
}

/// Every case of the module taken by the works of a life that ended, none of its own in flight:
/// the demand waits `render_graph.compile.retry_after_ms`, then is posted again, one post per
/// delay. Fault seen failing: no delay armed; the demand never posted again.
#[test]
fn cases_held_by_an_ended_life_are_waited_by_the_retry_delay() {
    let mut opened = Opened::new(8);
    let mut poster = FakePoster::refusing(t3dd_module::codes::BACKGROUND_BUSY);
    opened.deposit(1_000);
    let _ = opened.post(100, &mut poster);
    let delay = settings().retry_after_ns;
    assert_eq!(opened.graphs.next_due(), Some(100 + delay));
    let _ = opened.post(100 + delay / 2, &mut poster);
    assert_eq!(poster.asked, 1, "one post per delay");
    poster.refuse = None;
    assert_eq!(opened.post(100 + delay, &mut poster).posted, 1);
}

/// The reserve of the jobs full: the demand is posted again past the delay, without a
/// contribution. Fault seen failing: no delay armed; the demand never posted again.
#[test]
fn a_full_job_table_posts_again_after_the_retry_delay() {
    let mut opened = Opened::new(8);
    let mut poster = FakePoster::refusing(t3dd_tasks::codes::JOB_TABLE_FULL);
    opened.deposit(1_000);
    let _ = opened.post(0, &mut poster);
    let due = opened
        .graphs
        .next_due()
        .unwrap_or_else(|| panic!("a delay armed"));
    let facts = opened
        .graphs
        .compilation(opened.id, 0)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.state, crate::graphs::CompilationState::Waiting);
    assert_eq!(facts.refused, Some(t3dd_tasks::codes::JOB_TABLE_FULL));
    poster.refuse = None;
    assert_eq!(opened.post(due, &mut poster).posted, 1);
}

/// A scheduler that stops refuses the post: the demand is dropped, never asked again, the form
/// kept. Fault seen failing: a delay armed for `task.stopping`.
#[test]
fn a_stopping_scheduler_is_never_asked_again() {
    let mut opened = Opened::new(8);
    let mut poster = FakePoster::refusing(t3dd_tasks::codes::STOPPING);
    opened.deposit(1_000);
    let _ = opened.post(0, &mut poster);
    assert_eq!(opened.graphs.next_due(), None);
    for at in 1..=5 {
        let _ = opened.post(at * 1_000, &mut poster);
    }
    assert_eq!(poster.asked, 1, "never asked again");
}

/// Past the cap of the works of the module, the outputs that wait are posted by priority, then by
/// the age of their wait, never by their place. Fault seen failing: the posts in the order of the
/// places.
#[test]
fn outputs_past_the_cap_take_their_turn_by_priority_then_age() {
    const CAP: usize = 16;
    // An output whose capacity is given back: a demand `Normal`, the oldest.
    let mut opened = Opened::named(graphs(32), "shrinking", [200, 200]);
    let shrinking = opened.id;
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    let mut poster = FakePoster {
        cap: Some(CAP),
        ..FakePoster::default()
    };
    for at in 0..CAP {
        let id = opened.open(&format!("full{at}"));
        opened.deposit_on(id, 1_000);
    }
    assert_eq!(opened.post(1, &mut poster).posted, 16);
    opened.extent().write([64, 64]);
    let _ = opened.post(10, &mut poster);
    let _ = opened.post(2_000, &mut poster);
    // Three new outputs, opened in one order, asking in the other.
    let late: Vec<_> = ["x", "y", "z"]
        .iter()
        .map(|name| opened.open(name))
        .collect();
    for (at, id) in (3_000_u64..).zip(late.iter().rev()) {
        opened.deposit_on(*id, 1_000);
        let _ = opened.post(at, &mut poster);
    }
    let mut order = Vec::new();
    for at in 4_000..4_004_u64 {
        let ended = poster.posted[0].ticket;
        let _ = opened.end(&mut poster, ended, at);
        assert_eq!(opened.post(at, &mut poster).posted, 1, "at {at}");
        let next = late
            .iter()
            .chain(core::iter::once(&shrinking))
            .copied()
            .find(|id| {
                !order.contains(id)
                    && opened.graphs.compilation(*id, at).is_some_and(|facts| {
                        facts.state == crate::graphs::CompilationState::InFlight
                    })
            });
        order.push(next.unwrap_or_else(|| panic!("one posted at the end {at}")));
    }
    assert_eq!(order, [late[2], late[1], late[0], shrinking]);
}

/// A new arena alone binds the form in place again on its heaps, nothing compiled: one post, for
/// the output whose shape changed. Fault seen failing: a work posted for a new generation of the
/// arena alone.
#[test]
fn a_new_arena_alone_binds_again_without_compiling() {
    let mut opened = Opened::named(graphs(PLACES), "small", WINDOW);
    let small = opened.id;
    let large = opened.open("large");
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    let mut poster = FakePoster::default();
    opened.deposit_on(large, 4_000);
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    let report = opened.end_last(&mut poster, 0);
    assert_eq!(report.arenas, 1, "the arena grows for the large output");
    let report = opened.post(0, &mut poster);
    assert_eq!(
        (report.posted, report.rebound),
        (0, 1),
        "bound again, not compiled"
    );
    assert_eq!(poster.asked, 1);
    assert!(opened.takes(small), "a new graph on the new heaps");
}

/// A contribution deposited during the flight with the same declarations: the form that arrives
/// takes its code, never the code of before the post. Fault seen failing: the form that arrives
/// with the code of before the post.
#[test]
fn a_code_deposited_during_the_flight_enters_with_the_form() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = Window::on(&opened.device);
    let mut poster = FakePoster::default();
    opened.deposit_set(id, window.clear(&opened.log, "old"));
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    poster.start(last_ticket(&poster));
    opened.deposit_set(id, window.clear(&opened.log, "new"));
    assert_eq!(
        opened.post(1, &mut poster).posted,
        0,
        "the same declarations"
    );
    assert_eq!(opened.end_last(&mut poster, 1).compiled, 1);
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    assert_eq!(said(&opened.log), ["new"]);
}

/// A contribution deposited again with the same declarations at the point of service where the
/// arena of its device changed: the form in place is bound again on the new heaps with the new
/// code, and the code taken is counted. Fault seen failing: the code skipped when the form is
/// bound again, the old code left running.
#[test]
fn a_code_deposited_as_the_arena_changes_is_bound_again_with_it() {
    let mut opened = Opened::named(graphs(PLACES), "small", WINDOW);
    let small = opened.id;
    let large_log: Log = Arc::default();
    let large = open(
        &mut opened.graphs,
        (&opened.scheduler, &opened.device),
        "large",
        WINDOW,
        &large_log,
    );
    let window = Window::on(&opened.device);
    opened.deposit_set(small, window.scene(&opened.log, "old"));
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(small);
    let mut poster = FakePoster::default();
    opened.deposit_set(large, contribution(&opened.device, &large_log, 4_000));
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    assert_eq!(opened.end_last(&mut poster, 0).arenas, 1);
    opened.deposit_set(small, window.scene(&opened.log, "new"));
    let report = opened.post(0, &mut poster);
    assert_eq!(
        (report.posted, report.rebound, report.codes_taken),
        (0, 1, 1),
        "bound again with the code deposited"
    );
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    // Two passes, recorded each on a worker: which one is recorded first is free.
    let mut said = said(&opened.log);
    said.sort_unstable();
    assert_eq!(said, ["new", "show"]);
}

/// A contribution deposited again with the same declarations while a compilation of other words
/// is in flight goes to the form in place at once: that compilation interrupted, the new code
/// stays. Fault seen failing: the code left to the flight alone, lost when it is interrupted.
#[test]
fn a_code_deposited_during_a_flight_of_other_words_goes_to_the_form_in_place() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = Window::on(&opened.device);
    opened.deposit_set(id, window.scene(&opened.log, "old"));
    assert_eq!(opened.serve(0).compiled, 1);
    let _ = opened.takes(id);
    let mut poster = FakePoster::default();
    let (_, ticket) = opened.resized_and_posted(&mut poster);
    poster.start(ticket);
    opened.deposit_set(id, window.scene(&opened.log, "new"));
    assert_eq!(
        opened.post(2, &mut poster).codes_taken,
        1,
        "the code goes to the form in place during the flight"
    );
    opened.interrupt(&mut poster, ticket, 3);
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    let mut said = said(&opened.log);
    said.sort_unstable();
    assert_eq!(said, ["new", "show"]);
}

/// The shape goes back to the form in place during a flight: the flight is cancelled at rest,
/// or, begun, its form is let go at its end; nothing is posted again. Fault seen failing: the
/// stale form put in place, then a compilation posted again to come back.
#[test]
fn a_flight_the_shape_went_back_from_is_cancelled_or_let_go() {
    for begun in [false, true] {
        let mut opened = Opened::new(PLACES);
        opened.deposit_and_compile();
        let _ = opened.takes(opened.id);
        let mut poster = FakePoster::default();
        let (extent, ticket) = opened.resized_and_posted(&mut poster);
        if begun {
            poster.start(ticket);
        }
        extent.write([16, 16]);
        assert_eq!(opened.post(2, &mut poster).posted, 0, "begun: {begun}");
        assert_eq!(
            poster.cancels,
            [ticket],
            "its cancel at rest asked once, begun: {begun}"
        );
        let report = if begun {
            opened.end_last(&mut poster, 3)
        } else {
            let (_, work) = poster
                .cancelled
                .pop()
                .unwrap_or_else(|| panic!("the work cancelled"));
            opened
                .graphs
                .compile_ended(ticket, CompileEnd::Cancelled(work), &opened.compiler, 3)
        };
        assert_eq!(
            report.compiled, 0,
            "the stale form never comes into place, begun: {begun}"
        );
        assert!(!opened.takes(opened.id), "begun: {begun}");
        let facts = opened.facts();
        assert_eq!(
            (facts.compilations_cancelled, facts.compilations_stale),
            if begun { (0, 1) } else { (1, 0) },
            "every flight counted, begun: {begun}"
        );
        assert_eq!(
            opened.post(4, &mut poster).posted,
            0,
            "nothing posted again, begun: {begun}"
        );
    }
}

/// A capacity too large is given back after its wait even when forms of the same capacity come
/// meanwhile, at a steady pace. Fault seen failing: the wait begun again at each new form, the
/// memory never given back.
#[test]
fn steady_changes_never_keep_a_capacity_too_large() {
    let mut opened = Opened::sized(PLACES, [200, 200]);
    opened.deposit(1_000);
    assert_eq!(opened.serve(0).compiled, 1);
    opened.extent().write([64, 64]);
    assert_eq!(opened.serve(10).compiled, 0);
    let large = opened.capacity();
    // Another contribution within the wait: a form of the same capacity.
    opened.deposit(500);
    assert_eq!(opened.serve(500).compiled, 1);
    assert_eq!(
        opened.capacity(),
        large,
        "the same capacity during the wait"
    );
    assert_eq!(
        opened.serve(1_200).compiled,
        1,
        "made smaller once the first wait is over"
    );
    assert!(opened.capacity()[0] < large[0], "{:?}", opened.capacity());
}

/// A work finished without its form — its task cancelled by the scheduler before its step —
/// counts as interrupted, keeps the form in place and the time of the last compilation, and its
/// words are not posted again of themselves. Fault seen failing: nothing counted, the time of the
/// last compilation written as 0.
#[test]
fn a_compilation_finished_without_its_form_counts_as_interrupted() {
    let mut opened = Opened::new(PLACES);
    opened.deposit_and_compile();
    let last_ns = opened.facts().last_compile_ns;
    let mut poster = FakePoster::default();
    let (_, ticket) = opened.resized_and_posted(&mut poster);
    let mut work = taken(&mut poster, ticket);
    work.run(true);
    let report =
        opened
            .graphs
            .compile_ended(ticket, CompileEnd::Finished(work), &opened.compiler, 2);
    assert_eq!(report.compiled, 0);
    let facts = opened.facts();
    assert_eq!(
        (facts.compilations_interrupted, facts.last_compile_ns),
        (1, last_ns)
    );
    assert!(
        opened.graphs.image(opened.id).is_some(),
        "the form in place stays"
    );
    assert_eq!(opened.post(3, &mut poster).posted, 0);
}

/// A compilation cancelled by the command and ended without a board of the outputs is noted as
/// interrupted, never posted again of itself. Fault seen failing: its words posted again at the
/// next point of service.
#[test]
fn a_cancel_by_command_without_a_board_is_not_posted_again() {
    let mut opened = Opened::new(PLACES);
    let mut poster = FakePoster::default();
    let ticket = opened.deposit_and_post(&mut poster);
    let work = taken(&mut poster, ticket);
    opened
        .graphs
        .let_go_compilation(ticket, CompileEnd::Cancelled(work));
    assert_eq!(opened.post(1, &mut poster).posted, 0);
    assert_eq!(opened.facts().compilations_cancelled, 1);
}

/// A post refused for good keeps its code in the status of the output, at rest. Fault seen
/// failing: the code gone with the demand, the status idle without it.
#[test]
fn the_code_of_a_final_refusal_stays_in_the_status() {
    let mut opened = Opened::new(PLACES);
    let mut poster = FakePoster::refusing(t3dd_tasks::codes::STOPPING);
    opened.deposit(1_000);
    let _ = opened.post(0, &mut poster);
    let facts = opened
        .graphs
        .compilation(opened.id, 1)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.state, crate::graphs::CompilationState::Idle);
    assert_eq!(facts.refused, Some(t3dd_tasks::codes::STOPPING));
}

/// A refusal for the reserve counts only the output whose post was refused; the outputs that wait
/// behind it count nothing. Fault seen failing: every output due counted.
#[test]
fn a_refusal_counts_only_the_output_refused() {
    let mut opened = Opened::named(graphs(8), "first", WINDOW);
    let first = opened.id;
    let second = opened.open("second");
    opened.deposit_on(first, 1_000);
    opened.deposit_on(second, 1_000);
    let mut poster = FakePoster::refusing(t3dd_tasks::codes::JOB_TABLE_FULL);
    let _ = opened.post(0, &mut poster);
    assert_eq!(poster.asked, 1);
    let refused = |id| {
        opened
            .graphs
            .output_facts(id)
            .map(|facts| facts.compilations_refused_to_post)
            .unwrap_or_default()
    };
    assert_eq!(refused(first) + refused(second), 1);
}

/// A post refused for the cases while only the compilation of a closed output holds one waits for
/// its end, not for the retry delay. Fault seen failing: the delay armed, a post tried before any
/// case is free.
#[test]
fn a_closed_output_in_flight_is_waited_by_its_end() {
    let mut opened = Opened::named(graphs(8), "closed", WINDOW);
    opened.deposit(1_000);
    let mut poster = FakePoster {
        cap: Some(1),
        ..FakePoster::default()
    };
    assert_eq!(opened.post(0, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    poster.start(ticket);
    assert!(opened.graphs.close_output(opened.id).is_ok());
    let other = opened.open("other");
    opened.deposit_on(other, 1_000);
    let _ = opened.post(1, &mut poster);
    assert_eq!(poster.asked, 2, "refused for the cases");
    assert_eq!(
        opened.graphs.next_due(),
        None,
        "waited by the end of the orphan"
    );
    opened.interrupt(&mut poster, ticket, 2);
    assert_eq!(opened.post(2, &mut poster).posted, 1);
}

/// A refusal of a compilation whose shape went back to the form in place during its flight
/// answers words no one asks any more: let go and counted stale, never said nor noted. Fault seen
/// failing: the stale refusal said, counted refused, its words noted.
#[test]
fn a_stale_refusal_is_let_go_and_counted() {
    let mut opened = Opened::new(PLACES);
    opened.deposit_and_compile();
    let _ = opened.takes(opened.id);
    // One pass at most: the two passes of the contribution are refused.
    let mut narrow = settings();
    narrow.limit_passes = 1;
    opened.graphs.apply_settings(narrow);
    let mut poster = FakePoster::default();
    assert_eq!(opened.post(1, &mut poster).posted, 1);
    poster.start(last_ticket(&poster));
    opened.graphs.apply_settings(settings());
    assert_eq!(opened.post(2, &mut poster).posted, 0);
    let _ = opened.graphs.take_said().count();
    let report = opened.end_last(&mut poster, 3);
    assert_eq!((report.compiled, report.failed), (0, 0));
    assert_eq!(opened.graphs.take_said().count(), 0, "nothing said");
    let facts = opened.facts();
    assert_eq!((facts.refused, facts.compilations_stale), (0, 1));
    assert!(
        opened.graphs.image(opened.id).is_some(),
        "the form in place stays"
    );
}

/// The code of a refused post stands while its demand does: once the form in place answers the
/// shape again, the status shows none. Fault seen failing: the code of a refusal kept after its
/// demand went away.
#[test]
fn a_refusal_answered_by_the_form_in_place_no_longer_stands() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    opened.deposit_and_compile();
    let extent = opened.extent();
    extent.write([400, 400]);
    let mut poster = FakePoster::refusing(t3dd_tasks::codes::JOB_TABLE_FULL);
    let _ = opened.post(1, &mut poster);
    let refused = |graphs: &RenderGraphs| graphs.compilation(id, 2).and_then(|facts| facts.refused);
    assert_eq!(
        refused(&opened.graphs),
        Some(t3dd_tasks::codes::JOB_TABLE_FULL)
    );
    extent.write([16, 16]);
    let _ = opened.post(2, &mut poster);
    assert_eq!(refused(&opened.graphs), None);
}

/// A compilation finished without its form and ended without a board of the outputs counts as
/// interrupted, and is not posted again of itself. Fault seen failing: its words posted again at
/// the next point of service.
#[test]
fn a_work_without_its_form_and_without_a_board_is_not_posted_again() {
    let mut opened = Opened::new(PLACES);
    let mut poster = FakePoster::default();
    let ticket = opened.deposit_and_post(&mut poster);
    let mut work = taken(&mut poster, ticket);
    work.run(true);
    opened
        .graphs
        .let_go_compilation(ticket, CompileEnd::Finished(work));
    assert_eq!(opened.post(1, &mut poster).posted, 0);
    assert_eq!(opened.facts().compilations_interrupted, 1);
}

/// A post refused for good keeps its code when the shape then goes back to the form in place:
/// its demand went already, and the refusal still stands. Fault seen failing: the code cleared by
/// the form in place answering the shape.
#[test]
fn a_final_refusal_stays_when_the_shape_goes_back() {
    let mut opened = Opened::new(PLACES);
    opened.deposit_and_compile();
    let extent = opened.extent();
    extent.write([400, 400]);
    let mut poster = FakePoster::refusing(t3dd_tasks::codes::STOPPING);
    let _ = opened.post(1, &mut poster);
    extent.write([16, 16]);
    let _ = opened.post(2, &mut poster);
    assert_eq!(
        opened
            .graphs
            .compilation(opened.id, 3)
            .and_then(|facts| facts.refused),
        Some(t3dd_tasks::codes::STOPPING)
    );
}

/// A post refused for the cases goes with its demand when the shape goes back to words already
/// tried: no demand waits, so no refusal stands. Fault seen failing: the code kept because neither
/// the form in place nor a flight answers those words.
#[test]
fn a_refusal_goes_with_its_demand_back_to_words_tried() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    opened.deposit_and_compile();
    // The words of 400: tried, interrupted.
    let mut poster = FakePoster::default();
    let (extent, ticket) = opened.resized_and_posted(&mut poster);
    opened.interrupt(&mut poster, ticket, 2);
    // The words of 800: refused for the cases.
    extent.write([800, 800]);
    poster.refuse = Some(t3dd_module::codes::BACKGROUND_BUSY);
    let _ = opened.post(3, &mut poster);
    let refused = |graphs: &RenderGraphs| graphs.compilation(id, 4).and_then(|facts| facts.refused);
    assert_eq!(
        refused(&opened.graphs),
        Some(t3dd_module::codes::BACKGROUND_BUSY)
    );
    extent.write([400, 400]);
    let _ = opened.post(4, &mut poster);
    assert_eq!(refused(&opened.graphs), None);
}

/// A form finished while no board of the outputs is there is let go, counted, the time it took
/// kept, and its demand posted again at the next point of service. Fault seen failing: nothing
/// counted, the time of the compilation lost.
#[test]
fn a_form_without_a_board_is_counted_let_go() {
    let mut opened = Opened::new(PLACES);
    let mut poster = FakePoster::default();
    let ticket = opened.deposit_and_post(&mut poster);
    let mut work = taken(&mut poster, ticket);
    work.run(false);
    opened
        .graphs
        .let_go_compilation(ticket, CompileEnd::Finished(work));
    let facts = opened.facts();
    assert_eq!(facts.compilations_let_go, 1);
    assert!(facts.last_compile_ns > 0, "the time it took kept");
    assert_eq!(opened.post(1, &mut poster).posted, 1);
}

/// A pass that fails while `fault` is set: another contribution than the scene, on the window
/// `window` read through the cell `version`.
fn failing(window: TextureId, version: &VersionCell, fault: &Arc<AtomicBool>) -> PassSet {
    let (mut builder, out) = fixed_window(window, version.clone());
    let faults = crate::nodes_tests::Faults {
        fault: Arc::clone(fault),
    };
    clear_pass(&mut builder, "clear", out, Box::new(faults));
    declared(builder)
}

/// An output whose scene draws, then a form at fault tried in its place at the slot given: the
/// thread that runs it, its slot, the number of the form tried.
#[track_caller]
fn trying_a_fault(opened: &mut Opened) -> (AttachedThread, GraphSlot, u64) {
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_and_compile();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let window = target(&opened.device).0;
    let fault = Arc::new(AtomicBool::new(true));
    opened.deposit_set(opened.id, failing(window, &VersionCell::new(), &fault));
    opened.compile_once();
    let form = opened.tried_at(slot);
    (me, slot, form)
}

/// `a_new_texture_shown_is_read_at_the_next_image`: a texture published between two images is the
/// one the next image copies, of its size, by the graph in place; nothing is compiled, no graph is
/// made. The same for an output made again at another size, its extent written. Fault seen
/// failing: the texture bound with the form, the old one copied until a compilation.
#[test]
fn a_new_texture_shown_is_read_at_the_next_image() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = ShownWindow::new();
    let texture = |opened: &Opened, side: u32| crate::current::CurrentTexture {
        texture: target(&opened.device).0,
        extent: [side, side],
        format: TextureFormat::Rgba8Unorm,
    };
    window.output.publish(Some(texture(&opened, 16)));
    window.shown.publish(Some(texture(&opened, 8)));
    opened.deposit_set(id, window.contribution());
    opened.compile_once();
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    let compiled = opened.facts().compilations_posted;
    for side in [4, 32, 400] {
        let (shown, output) = (texture(&opened, side), texture(&opened, side * 2));
        window.shown.publish(Some(shown));
        window.output.publish(Some(output));
        opened.extent().write(output.extent);
        let report = opened.serve(u64::from(side));
        assert_eq!((report.posted, report.compiled), (0, 0), "side {side}");
        assert!(!opened.takes(id), "no graph made, side {side}");
        run_once(&mut me, slot);
        let seen = window.seen.lock().ok().and_then(|seen| *seen);
        assert_eq!(seen, Some([shown, output]), "read at once");
    }
    assert_eq!(opened.facts().compilations_posted, compiled);
}

/// `a_rejected_form_is_not_compiled_again_by_itself`: a form that loses its images gives way to
/// the one proved before it, whose graph draws again; ten points of service compile nothing; a
/// contribution deposited, even the same, compiles once. The rejection is said, counted, and its
/// code stands. Fault seen failing: the words rejected not noted, the form at fault compiled and
/// tried again without end.
#[test]
fn a_rejected_form_is_not_compiled_again_by_itself() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_and_compile();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let window = target(&opened.device).0;
    let version = VersionCell::new();
    let fault = Arc::new(AtomicBool::new(true));
    opened.deposit_set(id, failing(window, &version, &fault));
    opened.compile_once();
    let form = opened.tried_at(slot);
    let outcome = opened.outcome();
    run_once(&mut me, slot);
    assert_eq!(outcome.last().lost, Some(ImageLoss::PassFault));
    assert!(!outcome.gives_up(), "one image lost");
    run_once(&mut me, slot);
    assert!(outcome.gives_up(), "two in a row");
    let _: Vec<_> = opened.graphs.take_said().collect();
    let before = opened.graph_before(form);
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert_eq!(
        said,
        [Said::Rejected {
            output: id,
            lost: 2,
            form_before: true,
        }]
    );
    assert_eq!(
        opened.graphs.failure(id),
        Some(crate::RenderGraphError::FormRejected { lost: 2 })
    );
    // Asked again before the exchange is answered: no second rejection, no second graph.
    let again = opened.graphs.graph_before(id, form, &opened.compiler);
    assert!(matches!(again, Ok(GraphBefore::AlreadyRejected)));
    assert_eq!(opened.graphs.take_said().count(), 0, "rejected once");
    assert_eq!(opened.facts().forms_rejected, 1);
    forget(&opened.log);
    opened.exchange(slot, before);
    run_once(&mut me, slot);
    assert_eq!(outcome.last().lost, None, "the form before draws");
    assert_eq!(
        records(&opened.log),
        2,
        "its two passes, on the same objects"
    );
    let facts = opened.facts();
    assert_eq!(
        (facts.trial, facts.forms_held, facts.forms_rejected),
        (TrialState::Proved, 1, 1)
    );
    for at in 1..=10 {
        let report = opened.serve(at);
        assert_eq!((report.posted, report.compiled), (0, 0), "service {at}");
        assert!(!opened.takes(id), "service {at}");
    }
    // Other words of shape try the same declarations once more; rejected too, the first words
    // asked again stay rejected.
    let mut declared_order = settings();
    declared_order.order = OrderMode::Declared;
    opened.graphs.apply_settings(declared_order);
    assert_eq!(opened.serve(11).compiled, 1, "other words");
    let form = opened.tried_at(slot);
    for _ in 0..2 {
        run_once(&mut me, slot);
    }
    let before = opened.graph_before(form);
    opened.exchange(slot, before);
    opened.graphs.apply_settings(settings());
    assert_eq!(opened.serve(12).posted, 0, "rejected already");
    opened.deposit_set(id, failing(window, &version, &fault));
    assert_eq!(opened.serve(13).compiled, 1, "a contribution");
}

/// A pass the upload ring has no room for while `full` is set, in a form none sends by parts.
struct NoRoom {
    full: Arc<AtomicBool>,
}

impl PassRecord for NoRoom {
    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        if self.full.load(Ordering::Relaxed) {
            return Err(RecordFault {
                code: t3dd_gpu::codes::UPLOAD_FULL,
            });
        }
        Ok(())
    }
}

/// A form given up for want of room alone is tried again by itself, once an image found room and after
/// a wait twice as long each time; proved, it stays. Faults to see failing: the form never compiled again,
/// what it brings never drawn; compiled again while the ring has no room, or without a wait.
#[test]
fn a_form_rejected_for_want_of_room_is_tried_again() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_and_compile();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let full = Arc::new(AtomicBool::new(true));
    let (mut builder, out) = fixed_window(target(&opened.device).0, VersionCell::new());
    let record = NoRoom {
        full: Arc::clone(&full),
    };
    clear_pass(&mut builder, "clear", out, Box::new(record));
    opened.deposit_set(id, declared(builder));
    opened.compile_once();
    let outcome = opened.outcome();
    let give_up = |opened: &mut Opened, me: &mut AttachedThread| {
        let form = opened.tried_at(slot);
        for _ in 0..2 {
            run_once(me, slot);
        }
        assert!(outcome.gives_up(), "two in a row");
        let before = opened.graph_before(form);
        opened.exchange(slot, before);
    };
    let wait = settings().retry_after_ns;
    give_up(&mut opened, &mut me);
    run_once(&mut me, slot);
    assert!(!outcome.lacked_room(), "the form before has room");
    assert_eq!(opened.serve(wait - 1).posted, 0, "its wait");
    assert_eq!(opened.graphs.next_due(), Some(wait), "served by itself");
    assert!(!outcome.next_form_refused(), "one is to come");
    assert_eq!(opened.serve(wait).compiled, 1, "tried again");
    give_up(&mut opened, &mut me);
    // The second wait is over, and no image found room since.
    let second = wait + 2 * wait;
    assert_eq!(opened.serve(second).posted, 0, "no room yet");
    run_once(&mut me, slot);
    let third = second + 4 * wait;
    assert_eq!(opened.serve(third - 1).posted, 0, "its wait");
    assert_eq!(opened.serve(third).compiled, 1, "once more");
    full.store(false, Ordering::Relaxed);
    let form = opened.tried_at(slot);
    run_once(&mut me, slot);
    assert_eq!(outcome.last().lost, None, "it has room");
    assert_eq!(opened.graphs.form_proved(id, form), Ok(()));
    let facts = opened.facts();
    assert_eq!((facts.trial, facts.forms_rejected), (TrialState::Proved, 2));
    assert_eq!(opened.graphs.failure(id), None);
}

/// The code of a form given up by a command the card skipped is that of the image it was given up
/// by, taken as that image returned: another image that writes its own before the point of service,
/// or writes none, hides nothing. Fault seen failing: the code read off the images at the point of
/// service (that of the other image, or none while it is written).
#[test]
fn the_code_of_a_command_skipped_outlives_another_image() {
    /// Fixed (test): the number of the form.
    const FORM: u64 = 7;
    use t3dd_gpu::{ImageShortfall, codes};
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let outcome = opened.outcome();
    let falls = |short, code| {
        outcome
            .gathered_for_tests(FORM)
            .taken_back_by_for_tests(short, code);
    };
    falls(ImageShortfall::Faulty, codes::USAGE_MISMATCH);
    outcome.give_up(outcome.last());
    falls(ImageShortfall::NotResidentYet, codes::NOT_RESIDENT_YET);
    let code = opened.graphs.loss_code(id, FORM);
    assert_eq!(code, Some(codes::USAGE_MISMATCH), "another code");
    outcome.drew();
    falls(ImageShortfall::ObjectGone, codes::STALE_HANDLE);
    outcome.give_up(outcome.last());
    outcome
        .gathered_for_tests(FORM)
        .taken_back_for_tests(Some(ImageShortfall::Refused));
    let code = opened.graphs.loss_code(id, FORM);
    assert_eq!(code, Some(codes::STALE_HANDLE), "no code");
    assert_eq!(opened.graphs.loss_code(id, FORM), None, "taken once");
}

/// `a_passing_loss_never_rejects_a_form`: images refused by the card while a form is tried — the
/// region of its blocks still read by the card — leave it in place, whatever their
/// number, and prove nothing; the next image that leaves proves it. Fault seen failing: every
/// loss counted.
#[test]
fn a_passing_loss_never_rejects_a_form() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let window = Window::on(&opened.device);
    let (mut builder, out) = window.builder();
    builder.image_block(name_key("camera"), 64);
    clear_pass(&mut builder, "clear", out, Clear::of(&opened.log));
    opened.deposit_set(id, declared(builder));
    opened.compile_once();
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    let form = opened.tried_at(slot);
    let outcome = opened.outcome();
    // Every region sealed by an image the card does not end: the next ones find no reserve.
    crate::nodes_tests::hold_the_card(&opened.device, true);
    let mut lost = 0;
    while lost < 3 {
        run_once(&mut me, slot);
        match outcome.last().lost {
            None => assert_eq!(lost, 0, "the regions open first"),
            Some(loss) => {
                assert_eq!(loss, ImageLoss::NoReserve);
                lost += 1;
            }
        }
    }
    assert_eq!((outcome.lost_images(), outcome.gives_up()), (0, false));
    assert_eq!(opened.image().number(), form, "the form stays");
    assert_eq!(opened.facts().forms_rejected, 0);
    crate::nodes_tests::hold_the_card(&opened.device, false);
    run_once(&mut me, slot);
    assert_eq!(outcome.last().lost, None);
}

/// `four_forms_at_most_for_one_window`: ten contributions while no image leaves hold four forms
/// at most — the one proved, the one tried, the one deposited, the one ready —, and the first
/// image that leaves one alone. Fault seen failing: a form never proved kept once another is in
/// force, one more at each contribution.
#[test]
fn four_forms_at_most_for_one_window() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_and_compile();
    opened.take_into(slot);
    run_once(&mut me, slot);
    let before = live(&opened.device);
    let _ = target(&opened.device);
    let of_a_window = live(&opened.device) - before;
    let mut most = 0;
    let mut deposited = None;
    for permille in 1..=10 {
        opened.deposit(permille * 50);
        opened.compile_once();
        most = most.max(opened.facts().forms_held);
        // The exchange of the graph before answered one contribution late.
        if let Some(graph) = deposited.take() {
            opened.exchange(slot, graph);
        }
        deposited = opened.graphs.take_ready_graph(id);
        most = most.max(opened.facts().forms_held);
    }
    assert_eq!(most, 4);
    let last = deposited.unwrap_or_else(|| panic!("the last graph"));
    opened.exchange(slot, last);
    run_once(&mut me, slot);
    let end = opened.outcome().last();
    assert_eq!(end.lost, None);
    assert_eq!(opened.graphs.form_proved(id, end.form), Ok(()));
    assert_eq!(opened.facts().forms_held, 1);
    // The windows of the ten scenes and the one made above are the tests' own.
    assert_eq!(
        live(&opened.device),
        before + 11 * of_a_window,
        "the objects of one form alone"
    );
}

/// `an_arena_of_a_dead_device_is_never_used_again`: a device opened again under the number of one
/// that ended has an arena of its own: its first form makes its heaps, on it, and draws; that of
/// the first is forgotten once it ends. The first is held past the opening of the second, as by a
/// work that finishes: its arena is there to be found. Fault seen failing: the arena found by the
/// number alone, its heaps those of the other card.
#[test]
fn an_arena_of_a_dead_device_is_never_used_again() {
    /// Fixed (test): the number the module `gpu` gives its device at each opening.
    const NUMBER: u32 = 0;
    let mut opened = Opened::new(PLACES);
    opened.device.number_for_tests(NUMBER);
    opened.deposit_and_compile();
    assert!(opened.takes(opened.id));
    let (scheduler, device) = reference();
    device.number_for_tests(NUMBER);
    let id = open(
        &mut opened.graphs,
        (&scheduler, &device),
        "again",
        WINDOW,
        &opened.log,
    );
    let set = contribution(&device, &opened.log, 1_000);
    assert!(opened.graphs.close_output(opened.id).is_ok());
    let first = core::mem::replace(&mut opened.device, Arc::clone(&device));
    opened.deposit_set(id, set);
    opened.compiler = scheduler.graph_compiler();
    let report = opened.serve(1);
    assert_eq!((report.compiled, report.arenas), (1, 1), "heaps of its own");
    assert_eq!(live_heaps(&device), 1);
    assert_eq!(opened.graphs.device_memory().count(), 2, "one per device");
    // The first device ends: its last reference goes.
    drop(first);
    let _ = opened.serve(1);
    assert_eq!(
        opened.graphs.device_memory().count(),
        1,
        "the other forgotten"
    );
    let graph = opened.ready(id);
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    let outcome = opened
        .graphs
        .outcome_handle(id)
        .unwrap_or_else(|error| panic!("the outcome: {error}"));
    assert_eq!(outcome.last().lost, None);
}

/// `the_ring_of_the_times_follows_the_fastest_output`: the ring of the times covers
/// `render_graph.stats.history_ms` at the period of the fastest output, and never holds fewer
/// images than `render_graph.stats.history_images`; another size makes the image of the form
/// again, nothing compiled. Fault seen failing: the period of the first output alone.
#[test]
fn the_ring_of_the_times_follows_the_fastest_output() {
    use t3dd_base::NanoDuration;
    let mut opened = Opened::named(graphs(PLACES), "slow", WINDOW);
    let fast = opened.open("fast");
    let slow = opened.id;
    for id in [slow, fast] {
        opened.deposit_on(id, 1_000);
    }
    assert_eq!(opened.serve(0).compiled, 2);
    let rings = |opened: &Opened| {
        [slow, fast].map(|id| {
            opened
                .graphs
                .image(id)
                .map_or(0, |image| image.timing_images())
        })
    };
    let least = settings().timing_images;
    assert_eq!(rings(&opened), [least; 2]);
    // The history of the tests is 1 000 ns: ten images at 100 ns, fewer than the least at 500.
    for (id, period, images) in [(slow, 500, least), (fast, 100, 10), (fast, 500, least)] {
        assert_eq!(opened.graphs.set_period(id, NanoDuration(period)), Ok(()));
        let report = opened.serve(1);
        assert_eq!((report.posted, report.compiled), (0, 0), "nothing compiled");
        assert_eq!(rings(&opened), [images; 2], "a period of {period} ns");
        for id in [slow, fast] {
            let _ = opened.takes(id);
        }
    }
}

/// The owner of an output is asked back when a graph is ready for it, when the form in place takes
/// the code of a deposit, and when a compilation is refused; never by a point of service that
/// made nothing for it. Fault seen failing: the owner never asked, its new graph waiting for a
/// service that comes for something else.
#[test]
fn the_owner_is_asked_when_there_is_something_for_it() {
    let (scheduler, device) = reference();
    let owner = Owner::on(&scheduler);
    let mut opened =
        Opened::around_device((scheduler, device), graphs(PLACES), |graphs, on, log| {
            let desc = OutputDesc {
                owner: owner.service.clone(),
                ..output_desc(on.0, on.1, "window", WINDOW)
            };
            open_desc(graphs, desc, hooks(log))
        });
    let id = opened.id;
    let window = Window::on(&opened.device);
    let _ = owner.asked();
    opened.deposit_set(id, window.clear(&opened.log, "old"));
    let _ = opened.serve(0);
    assert!(owner.asked(), "a graph ready");
    let _ = opened.serve(1);
    assert!(!owner.asked(), "nothing for it");
    opened.deposit_set(id, window.clear(&opened.log, "new"));
    assert_eq!(opened.serve(2).codes_taken, 1);
    assert!(owner.asked(), "the code of a deposit");
    opened.deposit_set(id, window.refused_clear(&opened.log, "bad"));
    assert_eq!(opened.serve(3).failed, 1);
    assert!(owner.asked(), "a compilation refused");
}

/// A first compilation that ends without a form, interrupted or refused for good by the scheduler,
/// is said: the output shows why, its owner is asked and an event leaves; a contribution deposited
/// again compiles and clears it. Fault that turns it red: the end only counted (the owner waits
/// for ever for a graph no one makes).
#[test]
fn a_compilation_without_a_form_is_said_to_the_owner() {
    let (scheduler, device) = reference();
    let owner = Owner::on(&scheduler);
    let mut opened =
        Opened::around_device((scheduler, device), graphs(PLACES), |graphs, on, log| {
            let desc = OutputDesc {
                owner: owner.service.clone(),
                ..output_desc(on.0, on.1, "window", WINDOW)
            };
            open_desc(graphs, desc, hooks(log))
        });
    let error = crate::RenderGraphError::Refused {
        code: crate::codes::COMPILE_INTERRUPTED,
    };
    let mut poster = FakePoster::default();
    let ticket = opened.deposit_and_post(&mut poster);
    let _ = (owner.asked(), opened.graphs.take_said().count());
    opened.interrupt(&mut poster, ticket, 0);
    assert!(owner.asked(), "its owner asked");
    assert_eq!(opened.graphs.failure(opened.id), Some(error));
    assert_eq!(opened.post(1, &mut poster).posted, 0, "not tried again");
    assert!(opened.outcome().next_form_refused());
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert_eq!(
        said,
        [crate::graphs::Said::Refused {
            output: opened.id,
            error
        }]
    );
    // On its way again: no longer refused, whatever stands of the one before.
    opened.deposit(500);
    assert_eq!(opened.post(2, &mut poster).posted, 1);
    assert_eq!(opened.graphs.failure(opened.id), Some(error));
    assert!(!opened.outcome().next_form_refused());
    assert_eq!(opened.end_last(&mut poster, 3).compiled, 1);
    assert_eq!(opened.graphs.failure(opened.id), None);
}

/// Another extent asks the point of service of the module, the same one does not. Fault that turns
/// it red: the word alone written (a window made larger draws its scene at the size before until
/// something else asks the module).
#[test]
fn another_extent_asks_the_service_of_the_module() {
    let mut opened = Opened::new(PLACES);
    let module = Owner::on(&opened.scheduler);
    opened.graphs.set_service(module.service.clone());
    let _ = module.asked();
    let extent = opened.extent();
    extent.write(extent.read());
    assert!(!module.asked(), "the same");
    extent.write(extent.read().map(|side| side * 2));
    assert!(module.asked(), "another");
}

/// A graph refused for good by the conductor lets its form go: the one in force stays, its words
/// are not compiled again of themselves, a contribution is. Fault seen failing: the form refused
/// taken as in force, the one that draws let go under its graph.
#[test]
fn a_graph_refused_keeps_the_form_in_force() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    opened.deposit_and_compile();
    opened.take_into(slot);
    let form = opened.image().number();
    let held = live(&opened.device);
    opened.deposit(500);
    opened.compile_once();
    assert!(opened.graphs.take_ready_graph(id).is_some());
    let code = t3dd_tasks::codes::STOPPING;
    assert_eq!(opened.graphs.graph_refused(id, code), Ok(()));
    // The window of the second scene is the tests' own.
    assert_eq!(live(&opened.device), held + 1, "its objects given back");
    assert_eq!(opened.image().number(), form);
    run_once(&mut me, slot);
    assert_eq!(opened.outcome().last().lost, None);
    assert_eq!(opened.serve(1).posted, 0, "not of itself");
    opened.deposit(500);
    assert_eq!(opened.serve(2).compiled, 1);
}

/// A first form that loses its images has none before it: nothing draws in its place, and the
/// rejection says so. The memory trimmed while a form is tried lets the one before go, to the same
/// end. Fault seen failing: a graph given back on objects gone.
#[test]
fn a_form_without_one_before_it_gives_no_graph() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let (mut me, slot, form) = trying_a_fault(&mut opened);
    assert_eq!(opened.facts().forms_held, 2);
    let _ = opened.graphs.trim();
    assert_eq!(opened.facts().forms_held, 1, "the one before let go");
    for _ in 0..2 {
        run_once(&mut me, slot);
    }
    assert!(opened.outcome().gives_up());
    let _: Vec<_> = opened.graphs.take_said().collect();
    let before = opened.graphs.graph_before(id, form, &opened.compiler);
    assert!(matches!(before, Ok(GraphBefore::NoFormBefore)));
    let said: Vec<_> = opened.graphs.take_said().collect();
    assert_eq!(
        said,
        [Said::Rejected {
            output: id,
            lost: 2,
            form_before: false,
        }]
    );
    let again = opened.graphs.graph_before(id, form, &opened.compiler);
    assert!(matches!(again, Ok(GraphBefore::AlreadyRejected)));
}

/// A number that is not the one of the form on trial rejects nothing and says so, apart from a
/// form rejected already: one proved, one never made. Fault seen failing: the form on trial
/// rejected for the number of another.
#[test]
fn a_form_not_on_trial_is_never_rejected() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    opened.deposit_and_compile();
    let _ = opened.ready(id);
    let proved = opened.image().number();
    opened.deposit(500);
    opened.compile_once();
    assert!(opened.graphs.take_ready_graph(id).is_some());
    assert_eq!(opened.graphs.graph_in_force(id), Ok(()));
    for form in [proved, u64::MAX] {
        let answer = opened.graphs.graph_before(id, form, &opened.compiler);
        assert!(matches!(answer, Ok(GraphBefore::NotOnTrial)), "{form}");
    }
    let facts = opened.facts();
    assert_eq!(
        (facts.trial, facts.forms_rejected),
        (TrialState::OnTrial, 0)
    );
}

/// A clear of a current texture whose owner, once `replaced` holds another, destroys it and
/// publishes that one while the pass records.
struct Replaces {
    device: std::sync::Weak<GpuDevice>,
    cell: TextureCell,
    replaced: Mutex<Option<CurrentTexture>>,
}

impl PassRecord for Replaces {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        if let (Some(new), Some(old), Some(device)) = (
            self.replaced.locked().take(),
            self.cell.read(),
            self.device.upgrade(),
        ) {
            self.cell.publish(Some(new));
            assert!(
                device
                    .destroy(t3dd_gpu::DeviceObject::Texture(old.texture))
                    .is_ok()
            );
        }
        Ok(())
    }
}

/// `an_image_the_card_skipped_proves_no_form`: the texture of a form on trial destroyed between
/// the recording and the encoding — the card skips the commands that name it, and the image goes
/// to its end —: the image neither proves the form nor blames it, its output still shows (an object
/// gone never freezes a window), and the next image, on the new texture, records and proves. Fault seen failing: the image
/// taken for one that left, the form proved by commands no card ran.
#[test]
fn an_image_the_card_skipped_proves_no_form() {
    let mut opened = Opened::new(PLACES);
    let id = opened.id;
    let texture = |opened: &Opened| CurrentTexture {
        texture: target(&opened.device).0,
        extent: WINDOW,
        format: TextureFormat::Rgba8Unorm,
    };
    let cell = TextureCell::new(FirstEntry::WithoutContent);
    cell.publish(Some(texture(&opened)));
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let output = builder.import_texture(
        name_key("output"),
        ImportedTexture::Current(cell.clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let replaces = Replaces {
        device: Arc::downgrade(&opened.device),
        cell,
        replaced: Mutex::new(Some(texture(&opened))),
    };
    clear_pass(&mut builder, "clear", output, Box::new(replaces));
    opened.deposit_set(id, declared(builder));
    opened.compile_once();
    let (mut me, slot) = attached_with_slot(&opened.scheduler);
    let form = opened.tried_at(slot);
    let (outcome, image) = (opened.outcome(), opened.image());
    let content = image
        .content_slot(name_key("output"))
        .unwrap_or_else(|| panic!("the import"));
    run_once(&mut me, slot);
    let end = outcome.last();
    assert_eq!((end.form, end.lost), (form, Some(ImageLoss::Incomplete)));
    assert_eq!((outcome.lost_images(), outcome.gives_up()), (0, false));
    assert!(image.holds_content(content), "the window goes on");
    run_once(&mut me, slot);
    assert_eq!(outcome.last().lost, None, "the new texture");
    assert!(image.holds_content(content));
}

/// Fixed (test): the extent of the window the tests draw into (`Window::on`), which a depth beside
/// it takes.
const TARGET: [u32; 2] = [8, 8];

/// The window of the tests cleared with a transient depth of `extent` beside it, no shader reading
/// the depth: a form that holds a resource of its own, placed in the arena of its device.
fn with_depth(device: &GpuDevice, log: &Log, extent: [u32; 2]) -> PassSet {
    let (mut builder, out) = Window::on(device).builder();
    let depth = builder.texture(
        name_key("depth"),
        &DeclaredTextureDesc {
            extent: Extent::Explicit(extent),
            ..whole(TextureFormat::Depth32Float)
        },
    );
    let mut pass = builder.pass(name_key("draw"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.depth(depth, LoadAction::Clear([1.0; 4]), StoreAction::Store, true);
    pass.record(Clear::of(log));
    declared(builder)
}

/// On the device of `pair`, asked as the module asks it: a form with a transient depth is compiled
/// on another thread, comes into place with an arena of its true size, and its image leaves.
#[track_caller]
fn a_transient_depth_comes_into_service(pair: (Scheduler, Arc<GpuDevice>)) {
    let mut opened = Opened::around_device(pair, graphs_on_devices(), |graphs, on, log| {
        open(graphs, on, "window", WINDOW, log)
    });
    let id = opened.id;
    opened.deposit_set(id, with_depth(&opened.device, &opened.log, TARGET));
    let mut poster = FakePoster::default();
    let report = opened.post(0, &mut poster);
    assert_eq!((report.posted, report.compiled), (1, 0), "posted, not made");
    let ticket = last_ticket(&poster);
    let mut work = taken(&mut poster, ticket);
    let compiling = std::thread::spawn(move || {
        work.run(false);
        work
    });
    let work = compiling
        .join()
        .unwrap_or_else(|_| panic!("the compilation ended"));
    let report =
        opened
            .graphs
            .compile_ended(ticket, CompileEnd::Finished(work), &opened.compiler, 0);
    assert_eq!(report.compiled, 1, "{:?}", opened.graphs.failure(id));
    let [width, height] = TARGET.map(u64::from);
    let texels = width * height * TextureFormat::Depth32Float.texel_bytes();
    let arena = opened.image().form().region_arena_bytes();
    assert!(arena >= texels, "{arena} bytes hold the depth");
    // What the module `gpu` plays before the first image of new objects.
    assert!(t3dd_gpu::conformance::service_point(&opened.device).is_ok());
    let (mut me, slot) = opened.install_ready();
    run_once(&mut me, slot);
    assert_eq!(opened.outcome().last().lost, None);
}

/// A form that holds a transient depth, its footprint asked of the device by the compilation, off
/// the image, comes into service. Fault seen failing: a source without footprints, every size
/// infinite; the form is refused by its memory budget.
#[test]
fn a_form_with_a_transient_compiles_off_the_image() {
    a_transient_depth_comes_into_service(reference());
}

/// Plays `test` on the card through Metal; says it, and plays nothing, on a machine without an
/// adapter at the floor.
#[cfg(target_os = "macos")]
#[track_caller]
fn on_metal(test: impl FnOnce((Scheduler, Arc<GpuDevice>))) {
    use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, open_auto_device};
    use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

    let watched = t3dd_gpu::test_support::watched_device(
        &t3dd_tasks::SchedulerConfig::for_tests(1, 1),
        &one_level_machine(TEST_CORES),
        &|| {
            open_auto_device(
                &t3dd_gpu_metal::REALIZATION,
                &t3dd_gpu::DeviceOptions::default(),
            )
        },
    );
    match watched {
        Ok(Some(pair)) => test(pair),
        Ok(None) => eprintln!("{NO_ADAPTER_AT_THE_FLOOR}"),
        Err(refusal) => panic!("the device of Metal: {refusal}"),
    }
}

/// The same on the card, through Metal. Faults seen failing: a source without footprints; a view
/// asked for the depth no shader reads, which Metal refuses.
#[cfg(target_os = "macos")]
#[test]
fn a_form_with_a_transient_compiles_off_the_image_on_metal() {
    on_metal(a_transient_depth_comes_into_service);
}

/// What an import is named by in its form: the view a shader reads or writes it through, or the
/// neutral object of its kind, for want of a view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NamedBy {
    View,
    Neutral,
}

/// What the first use of the first pass of `set` is named by at two images, once `set` is
/// deposited on the output `id` and compiled; else the refusal of the form.
#[track_caller]
fn first_use_named_by(
    opened: &mut Opened,
    id: RenderOutputId,
    set: PassSet,
) -> Result<[NamedBy; 2], Option<RenderGraphError>> {
    opened.deposit_set(id, set);
    opened.serve(0);
    let Some(image) = opened.image_held(id) else {
        return Err(opened.graphs.failure(id));
    };
    let neutral = image.neutral();
    Ok([0, 1].map(|case| {
        let case = image.bound().case(0, case);
        let (index, unread) = match case.and_then(|case| case.bound.first().copied()) {
            Some(Bound::Texture { index, .. }) => (index, neutral.texture_index),
            Some(Bound::Buffer { index, .. }) => (index, neutral.buffer_index),
            None => panic!("a use of the first pass"),
        };
        if index == unread {
            NamedBy::Neutral
        } else {
            NamedBy::View
        }
    }))
}

/// A texture of `device` made for `usage` alone.
#[track_caller]
fn made_for(device: &GpuDevice, usage: TextureUsage) -> TextureId {
    let (account, name) = (test_account(), test_name("render_graph.tests.import"));
    let desc = TextureDesc::one_level(TARGET, TextureFormat::Rgba8Unorm, usage, account, name);
    device
        .create_texture(&desc, None)
        .unwrap_or_else(|error| panic!("a texture: {error}"))
}

/// On the device of `pair`, imports made for one use alone, each in an output of its own: a form
/// comes into place for each, and only an import a shader reads or writes has a view.
#[track_caller]
fn only_the_imports_of_the_shaders_have_a_view(pair: (Scheduler, Arc<GpuDevice>)) {
    let mut opened = Opened::around_device(pair, graphs_on_devices(), |graphs, on, log| {
        open(graphs, on, "window", WINDOW, log)
    });
    let mut named = Vec::new();
    for (name, usage, varying, leave) in [
        ("drawn", TextureUsage::RENDER_TARGET, false, Use::Color),
        (
            "drawn_varying",
            TextureUsage::RENDER_TARGET,
            true,
            Use::Color,
        ),
        (
            "copied",
            TextureUsage::COPY_DESTINATION,
            false,
            Use::CopyDest,
        ),
        (
            "written",
            TextureUsage::SHADER_WRITE,
            false,
            Use::StorageWrite(ReadStage::Compute),
        ),
        (
            "read",
            TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ),
            false,
            Use::Sampled(ReadStage::Fragment),
        ),
    ] {
        let id = opened.open(name);
        let made = || made_for(&opened.device, usage);
        let imported = if varying {
            ImportedTexture::Varying(vec![made(), made()])
        } else {
            ImportedTexture::Fixed {
                texture: made(),
                version: VersionCell::new(),
            }
        };
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let import = builder.import_texture(name_key("import"), imported, Use::Undefined, leave);
        let mut pass = builder.pass(name_key("fill"));
        match leave {
            Use::CopyDest => {
                pass.copy_to(DeclaredResource::Texture(import));
            }
            Use::StorageWrite(stage) => {
                pass.storage_write(import, stage, None);
            }
            _ => {
                pass.color(import, LoadAction::Clear([0.0; 4]), StoreAction::Store);
            }
        }
        pass.record(Box::new(Nothing));
        named.push((name, first_use_named_by(&mut opened, id, declared(builder))));
    }
    let expected = [
        ("drawn", NamedBy::Neutral),
        ("drawn_varying", NamedBy::Neutral),
        ("copied", NamedBy::Neutral),
        ("written", NamedBy::View),
        ("read", NamedBy::View),
    ];
    assert_eq!(named, expected.map(|(name, by)| (name, Ok([by; 2]))));
}

/// An import has a view when a shader reads or writes it, and only then. Fault seen failing: a
/// view made for every import.
#[test]
fn an_import_no_shader_touches_has_no_view() {
    only_the_imports_of_the_shaders_have_a_view(reference());
}

/// The same on the card, through Metal, which refuses the form instead. Faults seen failing: a
/// view made for every import; a view that reads for an import a shader only writes.
#[cfg(target_os = "macos")]
#[test]
fn an_import_no_shader_touches_has_no_view_on_metal() {
    on_metal(only_the_imports_of_the_shaders_have_a_view);
}

/// Fixed (test): the bytes of the imported buffers, room for the arguments of a command.
const IMPORTED_BYTES: u64 = 256;

/// A buffer of `device` made for `usage` alone.
#[track_caller]
fn buffer_made_for(device: &GpuDevice, usage: BufferUsage) -> BufferId {
    let desc = BufferDesc {
        bytes: IMPORTED_BYTES,
        kind: MemoryKind::Device,
        usage,
        account: test_account(),
        name: test_name("render_graph.tests.import"),
    };
    device
        .create_buffer(&desc, None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"))
}

/// On the device of `pair`, buffers imported for one use alone, each in an output of its own: a
/// form comes into place for each, and only a buffer a shader reads or writes has a view.
#[track_caller]
fn only_the_imported_buffers_of_the_shaders_have_a_view(pair: (Scheduler, Arc<GpuDevice>)) {
    let mut opened = Opened::around_device(pair, graphs_on_devices(), |graphs, on, log| {
        open(graphs, on, "window", WINDOW, log)
    });
    let written = Use::StorageWrite(ReadStage::Compute);
    let read = Use::StorageRead(ReadStage::Fragment);
    let mut named = Vec::new();
    for (name, usage, varying, import_use) in [
        ("written", BufferUsage::SHADER_WRITE, false, written),
        (
            "copied",
            BufferUsage::COPY_DESTINATION,
            false,
            Use::CopyDest,
        ),
        ("arguments", BufferUsage::INDIRECT, false, Use::IndirectArgs),
        (
            "arguments_varying",
            BufferUsage::INDIRECT,
            true,
            Use::IndirectArgs,
        ),
        ("read", BufferUsage::SHADER_READ, false, read),
        (
            "vertices",
            BufferUsage::SHADER_READ,
            false,
            Use::VertexIndex,
        ),
    ] {
        let id = opened.open(name);
        let made = || buffer_made_for(&opened.device, usage);
        let imported = if varying {
            ImportedBuffer::Varying(vec![made(), made()])
        } else {
            ImportedBuffer::Fixed {
                buffer: made(),
                version: VersionCell::new(),
            }
        };
        // What the module `gpu` plays: the buffers are resident, a view of them may be made.
        assert!(t3dd_gpu::conformance::service_point(&opened.device).is_ok());
        let (mut builder, out) = Window::on(&opened.device).builder();
        let import = builder.import_buffer(name_key("import"), imported, import_use, import_use);
        let mut pass = builder.pass(name_key("play"));
        match import_use {
            Use::StorageWrite(stage) => {
                pass.storage_write_buffer(import, stage);
            }
            Use::CopyDest => {
                pass.copy_to(DeclaredResource::Buffer(import));
            }
            Use::IndirectArgs => {
                pass.indirect_args(import);
            }
            Use::VertexIndex => {
                pass.vertex_or_index(import);
            }
            _ => {
                pass.storage_read_buffer(import, ReadStage::Fragment);
            }
        }
        // A pass that only reads the import draws into the window, or it is left out.
        if !matches!(import_use, Use::StorageWrite(_) | Use::CopyDest) {
            pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        }
        pass.record(Box::new(Nothing));
        named.push((name, first_use_named_by(&mut opened, id, declared(builder))));
    }
    let expected = [
        ("written", NamedBy::View),
        ("copied", NamedBy::Neutral),
        ("arguments", NamedBy::Neutral),
        ("arguments_varying", NamedBy::Neutral),
        ("read", NamedBy::View),
        ("vertices", NamedBy::View),
    ];
    assert_eq!(named, expected.map(|(name, by)| (name, Ok([by; 2]))));
}

/// An imported buffer has a view when a shader reads or writes it, and only then. Fault seen
/// failing: a view made for every imported buffer.
#[test]
fn an_imported_buffer_no_shader_touches_has_no_view() {
    only_the_imported_buffers_of_the_shaders_have_a_view(reference());
}

/// The same on the card, through Metal, which refuses the form instead. Faults seen failing: a
/// view made for every imported buffer; a view that reads for a buffer a shader only writes.
#[cfg(target_os = "macos")]
#[test]
fn an_imported_buffer_no_shader_touches_has_no_view_on_metal() {
    on_metal(only_the_imported_buffers_of_the_shaders_have_a_view);
}

/// A target of `device` that no shader touches, not even as it leaves, and a builder of a
/// contribution that imports it.
#[track_caller]
fn drawn_import(device: &GpuDevice) -> (TextureId, PassSetBuilder, DeclaredTexture) {
    let texture = made_for(device, TextureUsage::RENDER_TARGET);
    let imported = ImportedTexture::Fixed {
        texture,
        version: VersionCell::new(),
    };
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(name_key("import"), imported, Use::Undefined, Use::Color);
    (texture, builder, out)
}

/// An import destroyed, which no shader touches, refuses the form as a view of it would, the
/// output left without a form that names it. Fault seen failing: an import without a view never
/// asked whether it is there.
#[test]
fn an_import_gone_is_refused_without_a_view() {
    let mut opened = Opened::sized(PLACES, WINDOW);
    let (texture, mut builder, out) = drawn_import(&opened.device);
    clear_pass(&mut builder, "clear", out, Clear::of(&opened.log));
    let destroyed = opened
        .device
        .destroy(t3dd_gpu::DeviceObject::Texture(texture));
    assert!(destroyed.is_ok());
    let id = opened.id;
    let named = first_use_named_by(&mut opened, id, declared(builder));
    let Err(Some(RenderGraphError::Refused { code })) = named else {
        panic!("a destroyed import taken: {named:?}");
    };
    assert!(
        [
            t3dd_gpu::codes::STALE_HANDLE,
            t3dd_gpu::codes::USE_AFTER_DESTROY
        ]
        .contains(&code),
        "{code:?}"
    );
}

/// A pass left out of the form asks nothing of an import: a target drawn into, which only a pass
/// left out samples, has no view. Fault seen failing: the uses of every pass declared summed.
#[test]
fn an_import_asks_nothing_for_a_culled_pass() {
    let mut opened = Opened::sized(PLACES, WINDOW);
    let (_, mut builder, out) = drawn_import(&opened.device);
    clear_pass(&mut builder, "clear", out, Clear::of(&opened.log));
    let unread = builder.texture(name_key("unread"), &whole(TextureFormat::Rgba8Unorm));
    let mut left_out = builder.pass(name_key("left_out"));
    left_out.sample(out, ReadStage::Fragment, None);
    left_out.color(unread, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    left_out.record(Box::new(Nothing));
    let id = opened.id;
    assert_eq!(
        first_use_named_by(&mut opened, id, declared(builder)),
        Ok([NamedBy::Neutral; 2])
    );
}

/// An import made without the use of a read, which the passes write then read, is refused by
/// Metal. Fault seen failing: the view that writes asked alone.
#[cfg(target_os = "macos")]
#[test]
fn an_import_read_without_its_use_is_refused_on_metal() {
    on_metal(|pair| {
        let mut opened = Opened::around_device(pair, graphs_on_devices(), |graphs, on, log| {
            open(graphs, on, "window", WINDOW, log)
        });
        let imported = ImportedTexture::Fixed {
            texture: made_for(&opened.device, TextureUsage::SHADER_WRITE),
            version: VersionCell::new(),
        };
        let (mut builder, out) = Window::on(&opened.device).builder();
        let written = Use::StorageWrite(ReadStage::Compute);
        let import = builder.import_texture(name_key("import"), imported, Use::Undefined, written);
        let mut write = builder.pass(name_key("write"));
        write.storage_write(import, ReadStage::Compute, None);
        write.record(Box::new(Nothing));
        let mut read = builder.pass(name_key("read"));
        read.sample(import, ReadStage::Fragment, None);
        read.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        read.record(Box::new(Nothing));
        let id = opened.id;
        assert_eq!(
            first_use_named_by(&mut opened, id, declared(builder)),
            Err(Some(RenderGraphError::Refused {
                code: t3dd_gpu::codes::USAGE_MISMATCH
            }))
        );
    });
}

/// A pass that asks the index of each of its two buffers, and notes them.
struct AsksIndices {
    buffers: [crate::declare::BufferRead; 2],
    given: Arc<Mutex<Option<[BindIndex; 2]>>>,
}

impl PassRecord for AsksIndices {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        *self.given.locked() = Some(self.buffers.map(|read| ctx.bind(read.token())));
        Ok(())
    }
}

/// A pass that asks the index of the arguments of its indirect commands, which no shader reads, is
/// given the neutral buffer and counted; the index of its vertices is its own, not counted. Fault
/// seen failing: the neutral index given without a count.
#[test]
fn an_index_asked_without_a_use_of_the_shaders_is_counted() {
    let mut opened = Opened::sized(PLACES, WINDOW);
    let (mut builder, out) = Window::on(&opened.device).builder();
    let mut import = |name, usage, used| {
        let imported = ImportedBuffer::Fixed {
            buffer: buffer_made_for(&opened.device, usage),
            version: VersionCell::new(),
        };
        builder.import_buffer(name_key(name), imported, used, used)
    };
    let arguments = import("arguments", BufferUsage::INDIRECT, Use::IndirectArgs);
    let vertices = import("vertices", BufferUsage::SHADER_READ, Use::VertexIndex);
    assert!(t3dd_gpu::conformance::service_point(&opened.device).is_ok());
    let given = Arc::new(Mutex::new(None));
    let mut pass = builder.pass(name_key("draw"));
    let buffers = [
        pass.indirect_args(arguments),
        pass.vertex_or_index(vertices),
    ];
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(AsksIndices {
        buffers,
        given: Arc::clone(&given),
    }));
    opened.deposit_set(opened.id, declared(builder));
    opened.compile_once();
    let (mut me, slot) = opened.install_ready();
    let image = opened.image();
    run_once(&mut me, slot);
    let neutral = image.neutral().buffer_index;
    let asked = given
        .locked()
        .map(|asked| asked.map(|index| index == neutral));
    assert_eq!(asked, Some([true, false]));
    assert_eq!(image.counts.tokens_refused.load(Ordering::Relaxed), 1);
}

/// Each resource the form makes is asked for its footprint once, by the very description it is
/// created by: a depth, a target a shader reads, a buffer, a history. Fault seen failing: a use
/// left out of the question.
#[test]
fn the_question_and_the_creation_say_the_same_resource() {
    let mut opened = Opened::with(graphs_on_devices());
    let id = opened.id;
    let (mut builder, out) = Window::on(&opened.device).builder();
    let depth = builder.texture(name_key("depth"), &whole(TextureFormat::Depth32Float));
    let scene = scene_texture(&mut builder, 1_000);
    let lights = builder.buffer(name_key("lights"), &DeclaredBufferDesc { bytes: 64 });
    let taa = builder.history(name_key("taa"), &whole(TextureFormat::Rgba16Float), 2);
    let mut pass = builder.pass(name_key("gather"));
    pass.storage_write_buffer(lights, ReadStage::Compute);
    pass.previous(taa, ReadStage::Compute);
    pass.current(taa);
    pass.record(Box::new(Nothing));
    let mut pass = builder.pass(name_key("draw"));
    pass.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.depth(depth, LoadAction::Clear([1.0; 4]), StoreAction::Store, true);
    pass.record(Box::new(Nothing));
    let mut pass = builder.pass(name_key("show"));
    pass.sample(scene, ReadStage::Fragment, None);
    pass.storage_read_buffer(lights, ReadStage::Fragment);
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Nothing));
    opened.deposit_set(id, declared(builder));
    let _ = DESCRIBED.take();
    opened.compile_once();
    let mut described = DESCRIBED.take();
    assert_eq!(described.asked.len(), 4, "one question per resource");
    let buffers = described
        .asked
        .iter()
        .filter(|desc| matches!(desc, CardDesc::Buffer(_)))
        .count();
    assert_eq!(buffers, 1);
    assert_eq!(described.created.len(), 5, "the two layers of the history");
    // The layers of the history, made one after the other by one description.
    described.created.dedup();
    assert_eq!(described.asked, described.created);
}

/// Footprints rounded up to pages of so many bytes, as a card of large pages asks.
struct Paged(u64);

impl FootprintSource for Paged {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        Ok(Footprint {
            bytes: texel_bytes(shape).next_multiple_of(self.0),
            align: self.0,
        })
    }
}

/// Two outputs on two devices whose sizes differ each ask their own: the same scene takes another
/// place on each. Fault seen failing: the source of the first output shared by both.
#[test]
fn two_outputs_ask_their_own_device() {
    /// Fixed (test): the pages of the two devices, each past the scene of the tests.
    const PAGES: [u64; 2] = [1 << 16, 1 << 18];
    let (scheduler, device) = reference();
    let (other_scheduler, other) = reference();
    for (number, device) in [(0, &device), (1, &other)] {
        device.number_for_tests(number);
    }
    let first = device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate: {error}"));
    let footprints: FootprintsOf = Box::new(move |access| {
        let [page, other_page] = PAGES;
        Box::new(Paged(if access.same_gate(&first) {
            page
        } else {
            other_page
        }))
    });
    let mut opened = Opened::around_device(
        (scheduler, device),
        graphs_of(settings(), PLACES, footprints),
        |graphs, on, log| open(graphs, on, "window", WINDOW, log),
    );
    let id = open(
        &mut opened.graphs,
        (&other_scheduler, &other),
        "other",
        WINDOW,
        &opened.log,
    );
    opened.deposit(1_000);
    opened.deposit_set(id, contribution(&other, &opened.log, 1_000));
    let report = opened.serve(0);
    assert_eq!((report.compiled, report.arenas), (2, 2));
    let arenas = [opened.id, id].map(|id| {
        opened
            .graphs
            .image(id)
            .map_or(0, |image| image.form().region_arena_bytes())
    });
    assert_eq!(arenas, PAGES);
}

/// A device that ends while a compilation is in flight refuses the form by its name, and the form
/// in place stays. Fault seen failing: the closed gate given as an infinite size, the form refused
/// as past the memory budget.
#[test]
fn a_device_that_ends_refuses_the_form_by_its_name() {
    let (_scheduler, another) = reference();
    let mut opened = Opened::with(graphs_on_devices());
    let id = opened.id;
    let window = Window::on(&opened.device);
    opened.deposit_set(id, window.clear(&opened.log, "before"));
    opened.compile_once();
    let _ = opened.takes(id);
    let before = opened.image_held(id);
    opened.deposit_set(id, with_depth(&opened.device, &opened.log, TARGET));
    let mut poster = FakePoster::default();
    assert_eq!(opened.post(1, &mut poster).posted, 1);
    let access = opened
        .device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate: {error}"));
    // The device ends: its last reference goes.
    drop(core::mem::replace(&mut opened.device, another));
    let source = device_footprints(test_account())
        .unwrap_or_else(|error| panic!("the sources: {error}"))(&access);
    assert_eq!(
        source.footprint(&ResourceShape::Buffer { bytes: 64 }),
        Err(RenderGraphError::DeviceEnded)
    );
    assert_eq!(opened.end_last(&mut poster, 2).failed, 1);
    assert_eq!(
        opened.graphs.failure(id),
        Some(RenderGraphError::DeviceEnded)
    );
    assert!(opened.same_image(id, before.as_ref()), "the form in place");
}

/// A description the card refuses, a depth without a texel here, refuses the form with the name of
/// the resource and the code of the card, and the form in place stays. Fault seen failing: the
/// refusal swallowed, a resource of no byte placed.
#[test]
fn a_refused_description_names_its_resource() {
    let mut opened = Opened::with(graphs_on_devices());
    let id = opened.id;
    opened.deposit_set(id, with_depth(&opened.device, &opened.log, TARGET));
    opened.compile_once();
    let _ = opened.takes(id);
    let before = opened.image_held(id);
    opened.deposit_set(id, with_depth(&opened.device, &opened.log, [0, 8]));
    assert_eq!(opened.serve(1).failed, 1);
    let Some(failure) = opened.graphs.failure(id) else {
        panic!("the form is refused");
    };
    assert_eq!(
        failure,
        RenderGraphError::FootprintRefused {
            resource: name_key("depth"),
            code: t3dd_gpu::codes::INVALID_DESCRIPTION,
        }
    );
    assert_eq!(failure.resource(), Some(name_key("depth")));
    let said = failure.to_string();
    for part in [
        crate::codes::FOOTPRINT_REFUSED.as_str(),
        "resource depth",
        t3dd_gpu::codes::INVALID_DESCRIPTION.as_str(),
    ] {
        assert!(said.contains(part), "{said}");
    }
    assert!(opened.same_image(id, before.as_ref()), "the form in place");
}
