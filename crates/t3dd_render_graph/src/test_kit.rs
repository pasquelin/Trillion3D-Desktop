//! The aids the tests of the crate share: the passes and the footprints of the tests, the
//! descriptions of their textures, their passes of one use, the account of their objects, the
//! thread and the slots of their graphs. Built for the tests alone.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{handle_at, name_key};
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, MonotonicClock, NO_MODULES};
use t3dd_gpu::{LoadAction, StoreAction, TextureFormat, TextureId};
use t3dd_module::test_support::{PrepareGiven, TEST_DEDICATED_THREADS, host_values, prepare};
use t3dd_module::{
    ModuleBoard, ModuleDeclarations, ModuleDefinition, ModuleDemand, ModuleHost, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, ServiceRequester, StartOutput,
    StopContext,
};
use t3dd_settings::FactSet;
use t3dd_tasks::{AttachedRole, AttachedThread, BoundGraph, CoreOccupancy, GraphSlot, Scheduler};

use crate::compile::{CompiledRenderGraph, Footprint, FootprintSource, ResourceShape};
use crate::current::{CurrentTexture, CurrentTextures, FirstEntry, TextureCell};
use crate::declare::{
    ContributionId, DeclaredResource, DeclaredTexture, DeclaredTextureDesc, Extent,
    ImportedTexture, PassSet, PassSetBuilder, ReadStage, Use, UseToken,
};
use crate::error::RenderGraphError;
use crate::image::PlanSwitches;
use crate::record::{ImageFacts, PassContext, PassRecord, RecordFault, Stamp};

/// Fixed (test): every switch of the image on: the skips, the kept tapes, the cut of long passes.
pub(crate) const SWITCHES: PlanSwitches = PlanSwitches {
    skip_unchanged: true,
    kept: true,
    split: true,
};

/// Fixed (test): the switches of an image whose every pass records at each image: no kept tape.
pub(crate) const WITHOUT_KEPT: PlanSwitches = PlanSwitches {
    kept: false,
    ..SWITCHES
};

/// A pass that records nothing.
pub(crate) struct Nothing;

impl PassRecord for Nothing {
    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// Every resource a kibibyte.
pub(crate) struct Flat;

impl FootprintSource for Flat {
    fn footprint(&self, _shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        Ok(Footprint {
            bytes: 1_024,
            align: 256,
        })
    }
}

/// The bytes of the texels of `shape`, every level counted at full size; those of a buffer as
/// they are.
pub(crate) fn texel_bytes(shape: &ResourceShape) -> u64 {
    match *shape {
        ResourceShape::Texture {
            extent,
            mips,
            layers,
            samples,
            format,
            ..
        } => {
            u64::from(extent[0])
                * u64::from(extent[1])
                * u64::from(mips)
                * u64::from(layers)
                * u64::from(samples)
                * format.texel_bytes()
        }
        ResourceShape::Buffer { bytes } => bytes,
    }
}

/// A texture of `format`, one level, of `permille` of the output's extent.
pub(crate) fn scaled(format: TextureFormat, permille: u32) -> DeclaredTextureDesc {
    DeclaredTextureDesc {
        extent: Extent::OutputScaled { permille },
        format,
        mips: 1,
        layers: 1,
        samples: 1,
    }
}

/// A texture of `format` of the output's extent, one level.
pub(crate) fn whole(format: TextureFormat) -> DeclaredTextureDesc {
    scaled(format, 1_000)
}

/// The position of the pass `name` in `form`.
#[track_caller]
pub(crate) fn position(form: &CompiledRenderGraph, name: &str) -> usize {
    match form.pass_names().position(|pass| pass == name_key(name)) {
        Some(position) => position,
        None => panic!("the pass {name} is in the form"),
    }
}

/// The account of the objects the tests make.
#[track_caller]
pub(crate) fn test_account() -> t3dd_alloc::MemoryAccount {
    match t3dd_alloc::declare_account("render_graph.tests") {
        Ok(account) => account,
        Err(error) => panic!("an account: {error:?}"),
    }
}

/// The name `text` of an object the tests make.
#[track_caller]
pub(crate) fn test_name(text: &str) -> t3dd_collections::NameId {
    match t3dd_collections::intern(text) {
        Ok(name) => name,
        Err(error) => panic!("a name: {error:?}"),
    }
}

/// The contribution `builder` declared, refused by none of its rules.
#[track_caller]
pub(crate) fn declared(builder: PassSetBuilder) -> PassSet {
    match builder.finish() {
        Ok(set) => set,
        Err(error) => panic!("declared: {error}"),
    }
}

/// A clear of `target` by the pass `name`, recorded by `record`: the token of its use.
pub(crate) fn clear_pass(
    builder: &mut PassSetBuilder,
    name: &str,
    target: DeclaredTexture,
    record: Box<dyn PassRecord>,
) -> UseToken {
    let mut pass = builder.pass(name_key(name));
    let token = pass
        .color(target, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.record(record);
    token
}

/// A copy of `from` into `to` by the pass `name`, recorded by `record`.
pub(crate) fn copy_pass(
    builder: &mut PassSetBuilder,
    name: &str,
    from: DeclaredTexture,
    to: DeclaredTexture,
    record: Box<dyn PassRecord>,
) {
    let mut pass = builder.pass(name_key(name));
    pass.copy_from(DeclaredResource::Texture(from));
    pass.copy_to(DeclaredResource::Texture(to));
    pass.record(record);
}

/// The pass `name` that samples `from` in its fragments and paints `to`, cleared first,
/// recording nothing.
pub(crate) fn blit_pass(
    builder: &mut PassSetBuilder,
    name: &str,
    from: DeclaredTexture,
    to: DeclaredTexture,
) {
    let mut pass = builder.pass(name_key(name));
    pass.sample(from, ReadStage::Fragment, None);
    pass.color(to, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Nothing));
}

/// The thread of the test, a participant of `scheduler`.
#[track_caller]
pub(crate) fn attach(scheduler: &Scheduler) -> AttachedThread {
    match scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
    {
        Ok(me) => me,
        Err(error) => panic!("attached: {error}"),
    }
}

/// A slot of a graph of `scheduler`, empty.
#[track_caller]
pub(crate) fn reserve(scheduler: &Scheduler) -> GraphSlot {
    match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot: {error}"),
    }
}

/// Installs `graph` on `scheduler` at a slot of its own: the slot.
#[track_caller]
pub(crate) fn install(scheduler: &Scheduler, graph: BoundGraph) -> GraphSlot {
    let slot = reserve(scheduler);
    install_at(scheduler, slot, graph);
    slot
}

/// Installs `graph` on `scheduler` at `slot`, empty.
#[track_caller]
pub(crate) fn install_at(scheduler: &Scheduler, slot: GraphSlot, graph: BoundGraph) {
    if let Err(refused) = scheduler.install_graph(slot, graph) {
        panic!("installed: {}", refused.error);
    }
}

/// The module that owns the outputs of the tests, as `present` owns those of the windows: it
/// leaves the service of its life in `LEFT` as it is prepared, and does nothing.
struct OwnerModule;

/// The service the last preparation of `OwnerModule` left.
static LEFT: Mutex<Option<ServiceRequester>> = Mutex::new(None);
/// Held for the time of a preparation: one at a time leaves its service.
static PREPARING: Mutex<()> = Mutex::new(());
static OWNER_MODULE: OwnerModule = OwnerModule;
static PRESENT_OWNER: PresentModule = PresentModule::new(
    ModuleName("test_output_owner"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &OWNER_MODULE,
);

impl ModuleDefinition for OwnerModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LEFT.locked() = Some(context.opener().service_requester());
        Ok(Box::new(Self))
    }
}

impl PreparedModule for OwnerModule {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for OwnerModule {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// An owner of outputs of the tests: its host, held so that its life goes on, and its service.
pub(crate) struct Owner {
    board: Arc<ModuleBoard>,
    pub(crate) service: ServiceRequester,
    _host: ModuleHost,
}

impl Owner {
    /// An owner prepared on `scheduler`.
    #[track_caller]
    pub(crate) fn on(scheduler: &Scheduler) -> Self {
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            &[&PRESENT_OWNER],
            NO_MODULES,
            host_values(TEST_DEDICATED_THREADS),
            clock,
        )
        .unwrap_or_else(|error| panic!("the host of the owner: {error}"));
        let commands = t3dd_command::test_support::test_registry(&[], Vec::new())
            .unwrap_or_else(|error| panic!("the registry of the owner: {error}"));
        let given = PrepareGiven {
            facts: &FactSet::new(),
            settings: &[],
            clock,
        };
        let one = PREPARING.locked();
        prepare(&mut host, scheduler, &Arc::new(commands), &given, &|_| true)
            .unwrap_or_else(|error| panic!("the owner prepared: {error}"));
        let service = LEFT.locked().take();
        drop(one);
        Self {
            board: host.board(),
            service: service.unwrap_or_else(|| panic!("the service of the owner")),
            _host: host,
        }
    }

    /// Whether its service was asked since the last call.
    pub(crate) fn asked(&self) -> bool {
        self.board.take(ModuleDemand::WORK)
    }
}

/// The service of an owner of the tests that nobody watches: one for the process.
#[track_caller]
pub(crate) fn owner_service(scheduler: &Scheduler) -> ServiceRequester {
    static SERVICE: OnceLock<ServiceRequester> = OnceLock::new();
    SERVICE.get_or_init(|| Owner::on(scheduler).service).clone()
}

/// The texture of rank `rank` no card made, `side` by `side`.
pub(crate) fn named_texture(rank: u32, side: u32) -> CurrentTexture {
    CurrentTexture {
        texture: TextureId::from_raw(handle_at(rank)),
        extent: [side, side],
        format: TextureFormat::Rgba8Unorm,
    }
}

/// What a pass `Shows` was given at its last recording: its source, then its destination.
pub(crate) type Shown = Arc<Mutex<Option<[CurrentTexture; 2]>>>;

/// A copy of the current texture shown into the current output, as an owner of a window declares
/// it: not due while one of the two is missing. It names both to its card and notes them.
pub(crate) struct Shows {
    from: DeclaredTexture,
    to: DeclaredTexture,
    tokens: [UseToken; 2],
    seen: Shown,
    /// Its recordings.
    recorded: Arc<AtomicU32>,
}

impl PassRecord for Shows {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(1)
    }

    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        current.get(self.from).is_some() && current.get(self.to).is_some()
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let [from, to] = self.tokens.map(|token| ctx.current(token));
        let named = self.tokens.map(|token| ctx.texture(token));
        assert_eq!(named, [from, to].map(|read| read.map(|read| read.texture)));
        *self.seen.locked() = from.zip(to).map(|(from, to)| [from, to]);
        self.recorded.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

/// The two cells of a window of the tests, and what its copy was given.
pub(crate) struct ShownWindow {
    pub(crate) shown: TextureCell,
    pub(crate) output: TextureCell,
    pub(crate) seen: Shown,
    pub(crate) recorded: Arc<AtomicU32>,
}

impl ShownWindow {
    /// The cells of a window, nothing published.
    pub(crate) fn new() -> Self {
        Self {
            shown: TextureCell::new(FirstEntry::AsDeclared),
            output: TextureCell::new(FirstEntry::WithoutContent),
            seen: Arc::default(),
            recorded: Arc::default(),
        }
    }

    /// Its contribution: the pass `copy`, optional, its output kept.
    pub(crate) fn contribution(&self) -> PassSet {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let mut import = |name: &str, cell: &TextureCell| {
            builder.import_texture(
                name_key(name),
                ImportedTexture::Current(cell.clone()),
                Use::CopySource,
                Use::CopySource,
            )
        };
        let from = import("shown", &self.shown);
        let to = import("output", &self.output);
        self.declare(&mut builder, "copy", [from, to]);
        declared(builder)
    }

    /// Declares in `builder` the pass `name`, optional, its output kept: a copy of the first
    /// texture into the second, noted by this window.
    pub(crate) fn declare(
        &self,
        builder: &mut PassSetBuilder,
        name: &str,
        [from, to]: [DeclaredTexture; 2],
    ) {
        let mut pass = builder.pass(name_key(name));
        let tokens = [
            pass.copy_from(DeclaredResource::Texture(from)).token(),
            pass.copy_to(DeclaredResource::Texture(to)).token(),
        ];
        pass.optional().keeps_output();
        pass.record(Box::new(Shows {
            from,
            to,
            tokens,
            seen: Arc::clone(&self.seen),
            recorded: Arc::clone(&self.recorded),
        }));
    }

    /// The times its copy recorded.
    pub(crate) fn recordings(&self) -> u32 {
        self.recorded.load(Ordering::Relaxed)
    }
}
