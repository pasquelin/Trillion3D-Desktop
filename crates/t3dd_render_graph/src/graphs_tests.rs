//! The tests of the outputs and their point of service on the reference backend
//! (`docs/design/render-graph.md` §3.3, §3.7, §3.9, §3.10, §12), each named by the fault it
//! catches.

use core::num::NonZeroUsize;
use core::sync::atomic::AtomicU64;
use std::sync::Arc;

use t3dd_base::test_support::name_key;
use t3dd_base::{ModuleName, MonotonicClock};
use t3dd_gpu::{GpuDevice, LoadAction, StoreAction, TextureFormat};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use crate::compile::{Footprint, FootprintSource, OrderMode, ResourceShape};
use crate::compile_work::CompileEnd;
use crate::compile_work::fake::{FakePoster, serve_through};
use crate::declare::{
    ContributionId, DeclaredResource, DeclaredTexture, DeclaredTextureDesc, Extent,
    ImportedTexture, PassSet, PassSetBuilder, ReadStage, Use,
};
use crate::graphs::{GraphSettings, RenderGraphs, RenderOutputId};
use crate::image::PlanSwitches;
use crate::nodes_tests::{Clear, Hooks, Log, reference, run_once, target};
use crate::output::OutputDesc;
use crate::version::VersionCell;

/// Fixed (test): the alignment of the footprints of the tests, past any API's.
const ALIGN: u64 = 1 << 16;
/// Fixed (test): the factor of the footprints of the tests over the texels: generous, so that a
/// resource placed in an arena never meets the next one on any backend.
const ROOM: u64 = 4;

/// Footprints past what any backend asks.
struct Generous;

impl FootprintSource for Generous {
    fn footprint(&self, shape: &ResourceShape) -> Footprint {
        let bytes = match *shape {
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
                    * u64::from(mips * layers * samples)
                    * format.texel_bytes()
            }
            ResourceShape::Buffer { bytes } => bytes,
        };
        Footprint {
            bytes: (bytes * ROOM).div_ceil(ALIGN) * ALIGN,
            align: ALIGN,
        }
    }
}

/// A builder of a contribution and its window, `imported`, drawn into then sampled.
pub(crate) fn into_window(imported: ImportedTexture) -> (PassSetBuilder, DeclaredTexture) {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        imported,
        Use::Undefined,
        Use::Sampled(ReadStage::Fragment),
    );
    (builder, out)
}

/// The settings of the tests.
fn settings() -> GraphSettings {
    GraphSettings {
        order: OrderMode::Memory,
        alias: true,
        cuts: None,
        arena: None,
        headroom_permille: 125,
        warn_permille: 250,
        switches: PlanSwitches {
            skip_unchanged: true,
            kept: true,
            split: true,
        },
        limit_passes: 64,
        limit_resources: 64,
        timing: true,
        unused_window_ns: 1_000,
        shrink_after_ns: 1_000,
        release_after_ns: 1_000,
        neutral_buffer_bytes: 256,
        timing_images: 8,
        retry_after_ns: 20,
    }
}

/// The outputs of the tests, their contributions through a queue of `places`.
pub(crate) fn graphs(places: usize) -> RenderGraphs {
    RenderGraphs::new(
        ModuleName("render_graph"),
        settings(),
        NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN),
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        Arc::new(Generous),
        MonotonicClock::start(),
    )
}

/// A scene drawn into a transient of the output's extent, copied into the window: two passes.
pub(crate) fn contribution(device: &GpuDevice, log: &Log, permille: u32) -> PassSet {
    let (texture, _) = target(device);
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: VersionCell::new(),
    });
    let scene = builder.texture(
        name_key("scene"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    let mut pass = builder.pass(name_key("draw"));
    pass.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let mut pass = builder.pass(name_key("show"));
    pass.copy_from(DeclaredResource::Texture(scene));
    pass.copy_to(DeclaredResource::Texture(out));
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
}

/// An output of `name` of `extent` on `device`.
pub(crate) fn open(
    graphs: &mut RenderGraphs,
    device: &Arc<GpuDevice>,
    name: &str,
    extent: [u32; 2],
    log: &Log,
) -> RenderOutputId {
    graphs
        .open_output(
            OutputDesc {
                name: name_key(name),
                access: device
                    .image_access()
                    .unwrap_or_else(|error| panic!("the gate: {error}")),
                images_in_flight: 1,
                extent,
                guard_band_permille: 0,
                views: 1,
            },
            Box::new(Hooks(Arc::clone(log))),
        )
        .unwrap_or_else(|error| panic!("opened: {error}"))
}

/// Opened, a contribution deposited, served: a graph of the image ready, which runs and records
/// both passes; served again without change, nothing compiles. Fault seen failing: the key of
/// shape made of the number of the service, a form compiled at each service.
#[test]
fn shape_unchanged_compiles_nothing() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [32, 32], &log);
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    let compiler = scheduler.graph_compiler();
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        1,
        "{:?}",
        graphs.failure(id)
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        0,
        "an unchanged shape compiles nothing"
    );
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph of the image"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    assert_eq!(
        log.lock().map(|said| said.clone()).unwrap_or_default(),
        ["head", "record", "record", "lock", "notice"]
    );
}

/// An extent that moves under the capacity compiles nothing; one past it compiles a form of a
/// larger capacity. Fault seen failing: the capacity compared to the extent of the last form,
/// every glide compiled again.
#[test]
fn extent_change_under_capacity_never_recompiles() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [64, 64], &log);
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 500))
            .is_ok()
    );
    let compiler = scheduler.graph_compiler();
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([40, 70]);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        0,
        "under the headroom of an eighth"
    );
    extent.write([200, 64]);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        1,
        "past the capacity"
    );
    let capacity = graphs
        .image(id)
        .map(|image| image.form().capacity())
        .unwrap_or_default();
    assert!(
        capacity[0] >= 200,
        "the new capacity holds the extent: {capacity:?}"
    );
}

/// A full queue gives the contribution back, at once. Fault seen failing: a deposit that waits
/// for a place.
#[test]
fn contributions_never_wait() {
    let (_scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(1);
    let id = open(&mut graphs, &device, "window", [8, 8], &log);
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert!(
        sink.deposit(id, contribution(&device, &log, 1_000))
            .is_err(),
        "the second comes back"
    );
}

/// Without an output, a point of service compiles nothing and allocates nothing. Fault seen
/// failing: a table of the outputs rebuilt at each service.
#[test]
fn render_graph_without_outputs_costs_nothing() {
    let (scheduler, _device) = reference();
    let mut graphs = graphs(4);
    let compiler = scheduler.graph_compiler();
    let _ = serve_through(&mut graphs, &compiler, 0);
    let counted = allocation_counter::measure(|| {
        let report = serve_through(&mut graphs, &compiler, 0);
        assert_eq!(report.compiled, 0);
    });
    assert_eq!(counted.count_total, 0);
}

/// A second output whose transients need more than the arena of the device holds makes it
/// anew; the first output is bound again on it at the service its end calls, its kept tapes given
/// up with its old form, nothing compiled. Fault seen failing: the first output left on the heap
/// given back.
#[test]
fn arena_change_drops_the_kept_tapes_of_its_forms() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let small = open(&mut graphs, &device, "small", [16, 16], &log);
    let large = open(&mut graphs, &device, "large", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(small, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).arenas, 1);
    let before = graphs.image(small).map(|image| Arc::as_ptr(&image));
    assert!(
        graphs
            .sink()
            .deposit(large, contribution(&device, &log, 4_000))
            .is_ok()
    );
    let report = serve_through(&mut graphs, &compiler, 0);
    assert_eq!(report.arenas, 1, "the arena grows for the large output");
    assert_eq!(report.compiled, 1, "the large output alone is compiled");
    assert_eq!(
        report.rebound, 1,
        "the small output is bound again on the new arena"
    );
    let after = graphs.image(small).map(|image| Arc::as_ptr(&image));
    assert_ne!(
        before, after,
        "a new form, without the kept tapes of the old one"
    );
}

/// The thread of the test, a participant of `scheduler`.
fn attach(scheduler: &Scheduler) -> t3dd_tasks::AttachedThread {
    scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("attached: {error}"))
}

/// Installs `graph` on `scheduler`: its slot.
fn install(scheduler: &Scheduler, graph: t3dd_tasks::BoundGraph) -> t3dd_tasks::GraphSlot {
    let slot = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot: {error}"));
    if let Err(refused) = scheduler.install_graph(slot, graph) {
        panic!("installed: {}", refused.error);
    }
    slot
}

/// A capacity larger than a new form would take is kept for `shrink_after_ms`, then a smaller
/// form gives the memory back. Fault seen failing: a capacity never made smaller, the memory of a
/// window shrunk kept for its whole life.
#[test]
fn a_capacity_too_large_shrinks_after_its_wait() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [200, 200], &log);
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let compiler = scheduler.graph_compiler();
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([64, 64]);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 10).compiled,
        0,
        "kept during its wait"
    );
    assert!(
        graphs.next_due().is_some(),
        "the module asks to be served after the wait"
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 2_000).compiled,
        1,
        "made smaller after it"
    );
    let capacity = graphs
        .image(id)
        .map(|image| image.form().capacity())
        .unwrap_or_default();
    assert!(capacity[0] < 200, "{capacity:?}");
}

/// An arena that no form needs any more is given back after `release_after_ms`. Fault seen
/// failing: the heaps of a closed window held until the module stops.
#[test]
fn an_arena_without_forms_is_given_back_after_its_wait() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [32, 32], &log);
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let compiler = scheduler.graph_compiler();
    assert_eq!(serve_through(&mut graphs, &compiler, 0).arenas, 1);
    assert!(graphs.close_output(id).is_ok());
    assert_eq!(
        serve_through(&mut graphs, &compiler, 10).arenas_released,
        0,
        "kept during its wait"
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 5_000).arenas_released,
        1
    );
}

/// What a pass of a second contribution saw of the tokens it was given.
#[derive(Default)]
struct Seen {
    /// The index `bind` gave for the token of the other contribution.
    foreign_index: AtomicU64,
    /// Whether the block of the other contribution resolved.
    foreign_block: AtomicU64,
    /// The texture its own token names.
    own_texture: std::sync::Mutex<Option<t3dd_gpu::TextureId>>,
}

/// A pass that binds a token and a block of another contribution, and asks the texture of its
/// own token.
struct Foreign {
    foreign: crate::declare::UseToken,
    block: crate::declare::ImageBlockId,
    own: crate::declare::UseToken,
    seen: Arc<Seen>,
}

impl crate::record::PassRecord for Foreign {
    fn record(
        &self,
        ctx: &mut crate::record::PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), crate::record::RecordFault> {
        use core::sync::atomic::Ordering;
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

/// A token and an image block of another contribution, of the same ranks as the pass's own,
/// resolve to nothing in it, each refusal counted; its own token names its texture of the card,
/// for a copy. The neutral index the refusal gives is a texture of its own, never one of the
/// form. Fault seen failing: the token of the other contribution resolved by its ranks alone,
/// the pass reading a resource it never declared; the neutral index the first texture of the form.
#[test]
fn a_token_of_another_contribution_resolves_to_nothing() {
    use core::sync::atomic::Ordering;
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [8, 8], &log);
    let (texture, _) = target(&device);
    let import = |builder: &mut PassSetBuilder| {
        builder.import_texture(
            name_key("window"),
            ImportedTexture::Fixed {
                texture,
                version: VersionCell::new(),
            },
            Use::Undefined,
            Use::Sampled(ReadStage::Fragment),
        )
    };
    let mut first = PassSetBuilder::new(ContributionId(1), 0);
    let out = import(&mut first);
    let block = first.image_block(name_key("first_block"), 16);
    let mut pass = first.pass(name_key("first"));
    let foreign = pass
        .color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.record(Box::new(Clear {
        log: Arc::clone(&log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let first = first
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let mut second = PassSetBuilder::new(ContributionId(2), 1);
    let scene = second.texture(
        name_key("scene"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    let view = second.texture(
        name_key("view"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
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
    show.record(Box::new(Clear {
        log: Arc::clone(&log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let second = second
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    let sink = graphs.sink();
    assert!(sink.deposit(id, first).is_ok());
    assert!(sink.deposit(id, second).is_ok());
    let compiler = scheduler.graph_compiler();
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        1,
        "{:?}",
        graphs.failure(id)
    );
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph of the image"));
    let image = graphs
        .image(id)
        .unwrap_or_else(|| panic!("the image of the output"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    let neutral = image.neutral();
    assert_eq!(
        seen.foreign_index.load(Ordering::Relaxed),
        u64::from(neutral.texture_index.0),
        "the neutral index"
    );
    assert_eq!(seen.foreign_block.load(Ordering::Relaxed), 0);
    assert_eq!(image.counts.tokens_refused.load(Ordering::Relaxed), 2);
    let named = seen
        .own_texture
        .lock()
        .map(|texture| *texture)
        .ok()
        .flatten();
    assert!(named.is_some(), "its own token names its texture");
    assert_ne!(named, Some(texture), "the scene, not the window");
    for position in 0..image.form().passes.len() {
        let case = image
            .bound()
            .case(position, 0)
            .unwrap_or_else(|| panic!("the case of the pass"));
        assert!(
            case.bound.iter().all(|bound| match bound {
                crate::record::Bound::Texture { index, .. }
                | crate::record::Bound::Buffer { index, .. } =>
                    *index != neutral.texture_index && *index != neutral.buffer_index,
            }),
            "the neutral objects are none of the form's"
        );
    }
}

/// The objects of the card of the tests' account the device holds and does not retire.
fn live(device: &GpuDevice) -> usize {
    let account = t3dd_alloc::declare_account("render_graph.tests")
        .unwrap_or_else(|error| panic!("an account: {error:?}"));
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut count = 0;
    loop {
        let next = device.resource_list(None, Some(account), cursor, 64, &mut out);
        count += out.iter().filter(|entry| !entry.retiring).count();
        match next {
            Some(next) => cursor = next,
            None => return count,
        }
    }
}

/// The nodes of an owner that refuse to be placed once `broken`: a head ordered after a node
/// that is not.
struct Breaking {
    log: Log,
    broken: Arc<core::sync::atomic::AtomicBool>,
}

impl crate::output::OutputHooks for Breaking {
    fn head(&self) -> Vec<t3dd_tasks::NodeSpec> {
        let mut nodes = Hooks(Arc::clone(&self.log)).head();
        if self.broken.load(core::sync::atomic::Ordering::Relaxed) {
            for node in &mut nodes {
                node.order
                    .push(t3dd_tasks::OrderConstraint::After(usize::MAX));
            }
        }
        nodes
    }

    fn before_submit(&self) -> Option<t3dd_tasks::NodeSpec> {
        Hooks(Arc::clone(&self.log)).before_submit()
    }

    fn after_submit(&self) -> Vec<t3dd_tasks::NodeSpec> {
        Hooks(Arc::clone(&self.log)).after_submit()
    }
}

/// An output of `name` on `device` whose nodes refuse to be placed once `broken`.
fn open_breaking(
    graphs: &mut RenderGraphs,
    device: &Arc<GpuDevice>,
    name: &str,
    log: &Log,
    broken: &Arc<core::sync::atomic::AtomicBool>,
) -> RenderOutputId {
    graphs
        .open_output(
            OutputDesc {
                name: name_key(name),
                access: device
                    .image_access()
                    .unwrap_or_else(|error| panic!("the gate: {error}")),
                images_in_flight: 1,
                extent: [16, 16],
                guard_band_permille: 0,
                views: 1,
            },
            Box::new(Breaking {
                log: Arc::clone(log),
                broken: Arc::clone(broken),
            }),
        )
        .unwrap_or_else(|error| panic!("opened: {error}"))
}

/// A form refused after its objects were made gives them back, by the code of what refused it;
/// refused again on a later arena, it is tried once, not at each service. Fault seen failing: the
/// objects of a refused form held for the life of the module; a refusal tried and said at every
/// point of service, under the code of an unknown output.
#[test]
fn a_refused_form_gives_back_what_it_made_and_is_tried_once() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let broken = Arc::new(core::sync::atomic::AtomicBool::new(false));
    let mut graphs = graphs(4);
    let id = open_breaking(&mut graphs, &device, "window", &log, &broken);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let before = live(&device);
    broken.store(true, core::sync::atomic::Ordering::Relaxed);
    // A larger output grows the arena: the first is bound again, and refused.
    let large = open(&mut graphs, &device, "large", [16, 16], &log);
    assert!(
        graphs
            .sink()
            .deposit(large, contribution(&device, &log, 4_000))
            .is_ok()
    );
    let report = serve_through(&mut graphs, &compiler, 0);
    assert_eq!(report.failed, 1, "the rebinding refused");
    let failure = graphs.failure(id);
    assert!(
        matches!(failure, Some(crate::RenderGraphError::Refused { .. })),
        "{failure:?}"
    );
    let _ = graphs.take_ready_graph(large);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).failed,
        0,
        "not tried again"
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).failed,
        0,
        "not tried again"
    );
    let after = live(&device);
    // The large output made its own objects: only those, and the arena it grew, are more.
    let image = graphs
        .image(large)
        .unwrap_or_else(|| panic!("the large output"));
    let made_by_large = image.form().resources.len();
    assert!(
        after <= before + made_by_large + 1,
        "before {before}, after {after}: the refused form gave its objects back"
    );
}

/// The objects of a form replaced stay until the owner takes the new graph, then go. Fault seen
/// failing: the objects of the form in place destroyed at the compilation, its graph, still in
/// the stage, recording on handles gone.
#[test]
fn a_replaced_form_keeps_its_objects_until_the_new_graph_is_taken() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let first = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    let scene = first
        .bound()
        .case(0, 0)
        .and_then(|case| {
            case.bound.iter().find_map(|bound| match bound {
                crate::record::Bound::Texture { texture, .. } => Some(*texture),
                crate::record::Bound::Buffer { .. } => None,
            })
        })
        .unwrap_or_else(|| panic!("the scene"));
    let alive = |device: &GpuDevice| {
        device
            .resource(t3dd_gpu::DeviceObject::Texture(scene))
            .is_some_and(|entry| !entry.retiring)
    };
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert!(alive(&device), "kept while the old graph is in the stage");
    assert!(graphs.take_ready_graph(id).is_some());
    assert!(!alive(&device), "given back once the new graph is taken");
}

/// An output whose arena is its own keeps its heaps from one point of service to the next: no
/// form compiled again at each. Fault seen failing: the heaps of the output made anew at each
/// service, the arena of the device raised, every output compiled again forever.
#[test]
fn an_arena_of_its_own_compiles_once() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = RenderGraphs::new(
        ModuleName("render_graph"),
        GraphSettings {
            arena: Some(crate::policy::ArenaScope::Image),
            ..settings()
        },
        NonZeroUsize::MIN.saturating_add(3),
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        Arc::new(Generous),
        MonotonicClock::start(),
    );
    let one = open(&mut graphs, &device, "one", [16, 16], &log);
    let two = open(&mut graphs, &device, "two", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    for id in [one, two] {
        assert!(
            graphs
                .sink()
                .deposit(id, contribution(&device, &log, 1_000))
                .is_ok()
        );
    }
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 2);
    for _ in 0..3 {
        assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 0);
    }
}

/// Withdrawing every contribution stops the form: an empty one replaces it, and the arena no
/// form needs is given back after its wait. A withdrawal on a full queue comes back. Fault seen
/// failing: the last form left running after its contributions went, its arena held.
#[test]
fn withdrawing_every_contribution_stops_the_form() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(1);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(
        sink.withdraw(id, ContributionId(1)),
        Err(ContributionId(1)),
        "the queue is full"
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert!(sink.withdraw(id, ContributionId(1)).is_ok());
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        1,
        "an empty form"
    );
    let passes = graphs.image(id).map(|image| image.form().passes.len());
    assert_eq!(passes, Some(0));
    // The arena waits for the owner to take the empty graph: the old one still uses it.
    assert_eq!(
        serve_through(&mut graphs, &compiler, 10_000).arenas_released,
        0
    );
    assert!(graphs.take_ready_graph(id).is_some());
    assert_eq!(serve_through(&mut graphs, &compiler, 10).arenas_released, 0);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 10_000).arenas_released,
        1
    );
}

/// A setting read by each image changes no form; one that changes the shape compiles again.
/// Fault seen failing: every setting compiled every output again.
#[test]
fn a_setting_compiles_again_only_what_it_changes() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let mut changed = settings();
    changed.switches.kept = false;
    changed.switches.skip_unchanged = false;
    changed.shrink_after_ns = 7;
    graphs.apply_settings(changed);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        0,
        "read by each image"
    );
    changed.order = OrderMode::Declared;
    graphs.apply_settings(changed);
    assert_eq!(
        serve_through(&mut graphs, &compiler, 0).compiled,
        1,
        "a change of shape"
    );
}

/// A clear of the window, then an optional glow drawn over it, both stamped `stamp`.
pub(crate) fn with_glow(device: &GpuDevice, log: &Log, stamp: u64) -> PassSet {
    let (texture, _) = target(device);
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: VersionCell::new(),
    });
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(stamp)),
        block: None,
    }));
    let mut pass = builder.pass(name_key("glow"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.optional();
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(stamp)),
        block: None,
    }));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
}

/// An optional pass switched off stays off in the forms compiled after; switching it again to
/// the same state changes nothing. Fault seen failing: the switch kept in the image of a form, a
/// recompilation switching the pass on again.
#[test]
fn a_pass_switched_off_stays_off_across_forms() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, with_glow(&device, &log, 1)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert_eq!(graphs.switch(id, name_key("glow"), true), Ok(true));
    assert_eq!(
        graphs.switch(id, name_key("glow"), true),
        Ok(false),
        "nothing to change"
    );
    assert!(matches!(
        graphs.switch(id, name_key("clear"), true),
        Err(crate::RenderGraphError::NotOptional { .. })
    ));
    assert!(sink.deposit(id, with_glow(&device, &log, 2)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert_eq!(
        graphs.switch(id, name_key("glow"), true),
        Ok(false),
        "still off in the new form"
    );
}

/// The passes skipped are said again from zero with a new form. Fault seen failing: the count
/// said of the old form kept, the skips of the new one never said until they passed it.
#[test]
fn the_skips_said_start_again_with_a_new_form() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut me = attach(&scheduler);
    let slot = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot: {error}"));
    let mut run = |graphs: &mut RenderGraphs, images: usize| {
        let graph = graphs
            .take_ready_graph(id)
            .unwrap_or_else(|| panic!("a graph"));
        let _ = scheduler.clear_graph(slot);
        if let Err(refused) = scheduler.install_graph(slot, graph) {
            panic!("installed: {}", refused.error);
        }
        for _ in 0..images {
            run_once(&mut me, slot);
        }
    };
    assert!(sink.deposit(id, with_glow(&device, &log, 1)).is_ok());
    let _ = serve_through(&mut graphs, &compiler, 0);
    assert_eq!(graphs.switch(id, name_key("glow"), true), Ok(true));
    run(&mut graphs, 3);
    let _ = serve_through(&mut graphs, &compiler, 0);
    let _: Vec<_> = graphs.take_said().collect();
    assert!(sink.deposit(id, with_glow(&device, &log, 2)).is_ok());
    let _ = serve_through(&mut graphs, &compiler, 0);
    let _: Vec<_> = graphs.take_said().collect();
    run(&mut graphs, 1);
    let _ = serve_through(&mut graphs, &compiler, 0);
    let said: Vec<_> = graphs.take_said().collect();
    assert!(
        said.iter()
            .any(|said| matches!(said, crate::graphs::Said::Skipped { .. })),
        "{said:?}"
    );
}

/// A use never bound by the recordings of its pass is said once the window of the watch passed.
/// Fault seen failing: `render_graph.unused.window_ms` declared and read by nothing.
#[test]
fn a_use_never_bound_is_said_after_its_window() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = serve_through(&mut graphs, &compiler, 0);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    let _: Vec<_> = graphs.take_said().collect();
    let _ = serve_through(&mut graphs, &compiler, 500);
    assert!(
        !graphs
            .take_said()
            .any(|said| matches!(said, crate::graphs::Said::Unused { .. })),
        "within its window"
    );
    let _ = serve_through(&mut graphs, &compiler, 2_000);
    let unused = graphs
        .take_said()
        .filter(|said| matches!(said, crate::graphs::Said::Unused { .. }))
        .count();
    assert!(unused > 0, "the uses the tests' passes never bind");
    let _ = serve_through(&mut graphs, &compiler, 4_000);
    assert!(
        !graphs
            .take_said()
            .any(|said| matches!(said, crate::graphs::Said::Unused { .. })),
        "said once"
    );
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
    let mut graphs = graphs(4);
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
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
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
    let (_scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    assert!(id.is_text(&id.to_text()));
    for wrong in [
        "", "v", "0", "0v", "x1", "0v99", "99v1", "0v1v1", "+0v1", "00v1", "0v01", " 0v1", "0v+1",
    ] {
        assert!(!id.is_text(wrong) || wrong == id.to_text(), "{wrong}");
    }
}

/// The heaps of the tests' account the device holds and does not retire.
fn live_heaps(device: &GpuDevice) -> usize {
    let account = t3dd_alloc::declare_account("render_graph.tests")
        .unwrap_or_else(|error| panic!("an account: {error:?}"));
    let mut out = Vec::new();
    let _ = device.resource_list(
        Some(t3dd_gpu::ResourceSort::Heap),
        Some(account),
        0,
        64,
        &mut out,
    );
    out.iter().filter(|entry| !entry.retiring).count()
}

/// The heaps an arena replaced stay while an output whose new form needs no arena has not taken
/// its graph: its old graph, still in the stage, places its objects in them. Fault seen failing:
/// only the outputs whose new form holds the arena counted, the heaps of the old graph given
/// back under it.
#[test]
fn replaced_heaps_wait_for_every_output_between_two_forms() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).arenas, 1);
    let _ = graphs.take_ready_graph(id);
    assert_eq!(live_heaps(&device), 1);
    // A new form without transients, not taken: the old graph still places its scene.
    assert!(sink.deposit(id, with_glow(&device, &log, 1)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert!(graphs.trim() > 0);
    let _ = serve_through(&mut graphs, &compiler, 0);
    assert_eq!(live_heaps(&device), 1, "kept under the old graph");
    assert!(graphs.take_ready_graph(id).is_some());
    let _ = serve_through(&mut graphs, &compiler, 0);
    assert_eq!(
        live_heaps(&device),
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
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        t3dd_collections::intern("render_graph.tests.neutral")
            .unwrap_or_else(|error| panic!("a name: {error:?}")),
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
        let tape =
            crate::graphs::neutral_tape(&device, &objects, t3dd_gpu::PassRegion::image(0), api)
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

/// The window of the watch of a pass begins at its first recording, not at its form: a pass
/// recorded long after its form is not said at once. Fault seen failing: the window counted from
/// the form, a pass said unbound at its first recording.
#[test]
fn the_window_of_an_unbound_use_begins_at_its_first_recording() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = serve_through(&mut graphs, &compiler, 0);
    let _ = serve_through(&mut graphs, &compiler, 5_000);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    let unused = |graphs: &mut RenderGraphs| {
        graphs
            .take_said()
            .filter(|said| matches!(said, crate::graphs::Said::Unused { .. }))
            .count()
    };
    let _ = unused(&mut graphs);
    let _ = serve_through(&mut graphs, &compiler, 5_100);
    assert_eq!(unused(&mut graphs), 0, "its window begins now");
    let _ = serve_through(&mut graphs, &compiler, 6_200);
    assert!(unused(&mut graphs) > 0, "said once its window passed");
}

/// An output whose arena is one per image in flight makes a set of heaps and an object of each
/// transient per region of the upload ring: the image of one region never waits for the image
/// of another. Fault seen
/// failing: one arena for the output, the transients of two images in flight on the same bytes.
#[test]
fn an_arena_per_image_in_flight_makes_each_case_its_objects() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = RenderGraphs::new(
        ModuleName("render_graph"),
        GraphSettings {
            arena: Some(crate::policy::ArenaScope::Image),
            ..settings()
        },
        NonZeroUsize::MIN.saturating_add(3),
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        Arc::new(Generous),
        MonotonicClock::start(),
    );
    let id = graphs
        .open_output(
            OutputDesc {
                name: name_key("window"),
                access: device
                    .image_access()
                    .unwrap_or_else(|error| panic!("the gate: {error}")),
                images_in_flight: 2,
                extent: [16, 16],
                guard_band_permille: 0,
                views: 1,
            },
            Box::new(Hooks(Arc::clone(&log))),
        )
        .unwrap_or_else(|error| panic!("opened: {error}"));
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
    assert_eq!(
        live_heaps(&device),
        usize::try_from(device.upload_ring().regions()).unwrap_or(0),
        "one set of heaps per region of the upload ring"
    );
    let image = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    let scene = |case| {
        image.bound().case(0, case).and_then(|case| {
            case.bound.iter().find_map(|bound| match bound {
                crate::record::Bound::Texture { texture, .. } => Some(*texture),
                crate::record::Bound::Buffer { .. } => None,
            })
        })
    };
    assert!(scene(0).is_some());
    assert_ne!(scene(0), scene(1), "each case its scene");
}

/// The guard band of the reprojection enlarges the extent rendered on each side of each axis:
/// the capacity of the form holds it. Fault seen failing: the band ignored, the image rendered at
/// the extent of the surface, nothing for the reprojection to rotate in.
#[test]
fn guard_band_enlarges_the_rendered_extent() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = graphs
        .open_output(
            OutputDesc {
                name: name_key("window"),
                access: device
                    .image_access()
                    .unwrap_or_else(|error| panic!("the gate: {error}")),
                images_in_flight: 1,
                extent: [100, 50],
                guard_band_permille: 100,
                views: 1,
            },
            Box::new(Hooks(Arc::clone(&log))),
        )
        .unwrap_or_else(|error| panic!("opened: {error}"));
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
    assert_eq!(crate::output::rendered_extent([100, 50], 100), [120, 60]);
    let capacity = graphs
        .image(id)
        .map(|image| image.form().capacity())
        .unwrap_or_default();
    assert!(capacity[0] >= 120 && capacity[1] >= 60, "{capacity:?}");
}

/// A new form records everything at its first image: the kept tapes of the form before do not
/// survive it. Fault seen failing: the kept tapes of the old form taken back by the new one,
/// naming its objects gone.
#[test]
fn kept_tapes_do_not_survive_a_new_form() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut me = attach(&scheduler);
    let slot = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot: {error}"));
    let install_new = |graphs: &mut RenderGraphs| {
        let graph = graphs
            .take_ready_graph(id)
            .unwrap_or_else(|| panic!("a graph"));
        let _ = scheduler.clear_graph(slot);
        if let Err(refused) = scheduler.install_graph(slot, graph) {
            panic!("installed: {}", refused.error);
        }
    };
    let records = |log: &Log| {
        log.lock()
            .map(|said| said.iter().filter(|what| **what == "record").count())
            .unwrap_or_default()
    };
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    let _ = serve_through(&mut graphs, &compiler, 0);
    install_new(&mut graphs);
    run_once(&mut me, slot);
    if let Ok(mut said) = log.lock() {
        said.clear();
    }
    run_once(&mut me, slot);
    assert_eq!(records(&log), 0, "the old form takes its tapes back");
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    let _ = serve_through(&mut graphs, &compiler, 0);
    install_new(&mut graphs);
    if let Ok(mut said) = log.lock() {
        said.clear();
    }
    run_once(&mut me, slot);
    assert_eq!(records(&log), 2, "the new form records both passes");
}

/// A pass that binds the token of another pass of its own contribution gets the neutral index,
/// counted: a resource it did not declare cannot be bound. Fault seen failing: the token of the
/// pass before resolved by its rank of use alone.
#[test]
fn undeclared_resource_cannot_be_bound() {
    use core::sync::atomic::Ordering;
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [8, 8], &log);
    let (texture, _) = target(&device);
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: VersionCell::new(),
    });
    let block = builder.image_block(name_key("block"), 16);
    let mut pass = builder.pass(name_key("first"));
    let foreign = pass
        .color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.record(Box::new(Clear {
        log: Arc::clone(&log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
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
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    assert!(graphs.sink().deposit(id, set).is_ok());
    let compiler = scheduler.graph_compiler();
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let image = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    assert_eq!(
        seen.foreign_index.load(Ordering::Relaxed),
        u64::from(image.neutral().texture_index.0)
    );
    assert_eq!(image.counts.tokens_refused.load(Ordering::Relaxed), 1);
    assert_eq!(
        seen.own_texture
            .lock()
            .map(|texture| *texture)
            .ok()
            .flatten(),
        Some(texture),
        "its own token names the window"
    );
}

/// A use a pass never binds is said once its window passed, never removed, and a use kept even
/// when the reflection proves it unused is shown so by the commands. Fault seen failing: a use
/// never bound removed from the form on the observation alone; `keep_declared` read by nothing.
#[test]
fn declared_unused_is_reported_not_removed() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [8, 8], &log);
    let (texture, _) = target(&device);
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: VersionCell::new(),
    });
    let data = builder.buffer(
        name_key("data"),
        &crate::declare::DeclaredBufferDesc { bytes: 256 },
    );
    let mut pass = builder.pass(name_key("fill"));
    let token = pass.storage_write_buffer(data, ReadStage::Compute).token();
    pass.keep_declared(token);
    pass.record(Box::new(Clear {
        log: Arc::clone(&log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let mut pass = builder.pass(name_key("draw"));
    pass.storage_read_buffer(data, ReadStage::Fragment);
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Clear {
        log: Arc::clone(&log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let set = builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"));
    assert!(graphs.sink().deposit(id, set).is_ok());
    let compiler = scheduler.graph_compiler();
    let _ = serve_through(&mut graphs, &compiler, 0);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let image = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    let form = image.form();
    let fill = form
        .pass_names()
        .position(|name| name == name_key("fill"))
        .unwrap_or_else(|| panic!("the fill"));
    let texts: Vec<String> = form
        .uses_at(fill)
        .iter()
        .map(|used| crate::commands::use_text(form, used))
        .collect();
    assert_eq!(texts, ["data:General:kept"]);
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    let _ = serve_through(&mut graphs, &compiler, 100);
    let _ = serve_through(&mut graphs, &compiler, 2_000);
    let unused = graphs
        .take_said()
        .filter(|said| matches!(said, crate::graphs::Said::Unused { .. }))
        .count();
    assert_eq!(unused, 2, "the buffer neither pass binds, said");
    assert_eq!(
        image.form().uses_at(fill).len(),
        1,
        "said only: the observation removes nothing"
    );
}

/// What a pass saw at each image it recorded: the region of the image and the object of its
/// token.
type Sightings = Arc<std::sync::Mutex<Vec<(u32, Option<t3dd_gpu::TextureId>)>>>;

/// A pass that notes the region of each image it records and the texture of its token.
struct Sees {
    token: crate::declare::UseToken,
    seen: Sightings,
}

impl crate::record::PassRecord for Sees {
    fn record(
        &self,
        ctx: &mut crate::record::PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), crate::record::RecordFault> {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push((ctx.facts().region(), ctx.texture(self.token)));
        }
        Ok(())
    }
}

/// The scene of `contribution`, its drawing noting in `seen` the region of each image and the
/// scene it drew into.
fn seen_scene(device: &GpuDevice, log: &Log, seen: &Sightings) -> PassSet {
    let (texture, _) = target(device);
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: VersionCell::new(),
    });
    let scene = builder.texture(
        name_key("scene"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    let mut pass = builder.pass(name_key("draw"));
    let token = pass
        .color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.record(Box::new(Sees {
        token,
        seen: Arc::clone(seen),
    }));
    let mut pass = builder.pass(name_key("show"));
    pass.copy_from(DeclaredResource::Texture(scene));
    pass.copy_to(DeclaredResource::Texture(out));
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
}

/// The outputs of the tests, their transients in an arena per image in flight.
fn graphs_per_image() -> RenderGraphs {
    RenderGraphs::new(
        ModuleName("render_graph"),
        GraphSettings {
            arena: Some(crate::policy::ArenaScope::Image),
            ..settings()
        },
        NonZeroUsize::MIN.saturating_add(3),
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        Arc::new(Generous),
        MonotonicClock::start(),
    )
}

/// Two outputs on one device, each of one image in flight, their transients in an arena per
/// image in flight: an image draws into the scene of the region the device gave it, one per
/// region, never the scene of another region, which an image of the output may still use. Fault
/// seen failing: the case of an image taken as its number modulo the images in flight of its
/// output, one scene for every image of the output, whatever region the device gave it.
#[test]
fn an_arena_per_image_follows_the_region_of_the_image() {
    let (scheduler, device) = reference();
    let regions = device.upload_ring().regions();
    assert!(regions > 1, "the device has {regions} regions");
    let log: Log = Arc::default();
    let mut graphs = graphs_per_image();
    let seen: Sightings = Arc::default();
    let one = open(&mut graphs, &device, "one", [16, 16], &log);
    let two = open(&mut graphs, &device, "two", [16, 16], &log);
    let sink = graphs.sink();
    assert!(sink.deposit(one, seen_scene(&device, &log, &seen)).is_ok());
    assert!(
        sink.deposit(two, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let compiler = scheduler.graph_compiler();
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 2);
    let mut me = attach(&scheduler);
    let slot_one = install(
        &scheduler,
        graphs
            .take_ready_graph(one)
            .unwrap_or_else(|| panic!("a graph")),
    );
    let slot_two = install(
        &scheduler,
        graphs
            .take_ready_graph(two)
            .unwrap_or_else(|| panic!("a graph")),
    );
    // The two in turn: the claims of the device alternate, the images of the first output take
    // every region.
    let turns = usize::try_from(regions).unwrap_or(0) * 2;
    for _ in 0..turns {
        run_once(&mut me, slot_one);
        run_once(&mut me, slot_two);
    }
    let seen = seen.lock().map(|seen| seen.clone()).unwrap_or_default();
    assert_eq!(seen.len(), turns);
    let mut scenes: Vec<(u32, Option<t3dd_gpu::TextureId>)> = seen.clone();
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
/// alias, read before the gathering submits them.
fn aliases(image: &crate::nodes::OutputImage, device: &GpuDevice) -> Vec<t3dd_gpu::DeviceObject> {
    for region in 0..device.upload_ring().regions() {
        let _ = device.begin_upload_region(region);
    }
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
/// not repeat. Fault seen failing: a transient alone in its bytes left without a cut of alias at
/// the first image of a new form, its bytes those of an object of the form before.
#[test]
fn a_new_form_on_the_heaps_of_the_one_before_takes_them_over() {
    let (scheduler, device) = reference();
    let regions = usize::try_from(device.upload_ring().regions()).unwrap_or(0);
    let log: Log = Arc::default();
    let mut graphs = graphs_per_image();
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let first = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    for _ in 0..regions {
        assert!(
            aliases(&first, &device).is_empty(),
            "a first form on heaps of its own: nothing to take over"
        );
    }
    let heaps = live_heaps(&device);
    // A smaller scene: the heaps in place hold it.
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let _ = serve_through(&mut graphs, &compiler, 0);
    assert_eq!(live_heaps(&device), heaps, "the heaps in place kept");
    let second = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    for region in 0..regions {
        let taken = aliases(&second, &device);
        assert_eq!(
            taken.len(),
            1,
            "the scene takes the bytes of region {region} over"
        );
    }
    for _ in 0..regions {
        assert!(aliases(&second, &device).is_empty(), "taken over once");
    }
}

/// The heaps of every case of an arena per image in flight are given back: those of a form
/// replaced by a larger one once its owner took the new graph, and those in place when the
/// output closes. Fault seen failing: the heaps of the first case alone given back, the others
/// held for the life of the module.
#[test]
fn the_heaps_of_every_case_are_given_back() {
    let (scheduler, device) = reference();
    let regions = usize::try_from(device.upload_ring().regions()).unwrap_or(0);
    let log: Log = Arc::default();
    let mut graphs = graphs_per_image();
    let id = open(&mut graphs, &device, "window", [128, 128], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert!(graphs.take_ready_graph(id).is_some());
    assert_eq!(live_heaps(&device), regions, "one set per region");
    // A larger scene: a set of larger heaps per region, those before given back once the new
    // graph is taken.
    assert!(sink.deposit(id, contribution(&device, &log, 2_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert_eq!(live_heaps(&device), regions * 2, "the old graph still runs");
    assert!(graphs.take_ready_graph(id).is_some());
    assert_eq!(
        live_heaps(&device),
        regions,
        "the heaps replaced, every case"
    );
    assert!(graphs.close_output(id).is_ok());
    assert_eq!(
        live_heaps(&device),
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert_eq!(graphs.shape_key(id), None, "nothing tried yet");
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    assert_eq!(graphs.shape_hashes, 1);
    let key = graphs.shape_key(id);
    assert!(key.is_some());
    for at in 1..4 {
        assert_eq!(serve_through(&mut graphs, &compiler, at).compiled, 0);
    }
    assert_eq!(graphs.shape_hashes, 1, "nothing changed, nothing hashed");
    assert_eq!(graphs.shape_key(id), key);
    let mut changed = settings();
    changed.order = OrderMode::Declared;
    graphs.apply_settings(changed);
    assert_eq!(serve_through(&mut graphs, &compiler, 10).compiled, 1);
    assert_eq!(graphs.shape_hashes, 2, "hashed once for the change");
    assert_ne!(graphs.shape_key(id), key);
}

/// A scene drawn into a transient with a clear of a window of two images in flight, imported one
/// texture per image, then copied into it: both passes have a cycle of two.
fn varying_scene(device: &GpuDevice, log: &Log, permille: u32) -> PassSet {
    let (mut builder, out) = into_window(ImportedTexture::Varying(vec![
        target(device).0,
        target(device).0,
    ]));
    let scene = builder.texture(
        name_key("scene"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    // The scene drawn first by a pass of a cycle of two: it also clears the window.
    let mut pass = builder.pass(name_key("draw"));
    pass.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    let mut pass = builder.pass(name_key("show"));
    pass.copy_from(DeclaredResource::Texture(scene));
    pass.copy_to(DeclaredResource::Texture(out));
    pass.record(Box::new(Clear {
        log: Arc::clone(log),
        stamp: Arc::new(AtomicU64::new(1)),
        block: None,
    }));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
}

/// A pass whose cycle is longer than one takes the heaps over once per region, whatever case of
/// its cycle the image of the region takes: the objects follow the region alone. Fault seen
/// failing: one flag of taking over per case of the cycle times the regions, the cases no image
/// visits never cleared, the takings over repeated past the first image of each region, and the
/// gathering sweeping every pass at every image.
#[test]
fn a_new_form_takes_the_heaps_over_once_per_region_whatever_its_cycle() {
    let (scheduler, device) = reference();
    let regions = usize::try_from(device.upload_ring().regions()).unwrap_or(0);
    let log: Log = Arc::default();
    let mut graphs = graphs_per_image();
    let id = graphs
        .open_output(
            OutputDesc {
                name: name_key("window"),
                access: device
                    .image_access()
                    .unwrap_or_else(|error| panic!("the gate: {error}")),
                images_in_flight: 2,
                extent: [16, 16],
                guard_band_permille: 0,
                views: 1,
            },
            Box::new(Hooks(Arc::clone(&log))),
        )
        .unwrap_or_else(|error| panic!("opened: {error}"));
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(id, varying_scene(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    assert!(sink.deposit(id, varying_scene(&device, &log, 500)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let second = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    for region in 0..regions {
        assert_eq!(
            aliases(&second, &device).len(),
            1,
            "the scene takes the bytes of region {region} over"
        );
    }
    for _ in 0..regions * 2 {
        assert!(
            aliases(&second, &device).is_empty(),
            "taken over once per region"
        );
    }
}

/// A pass that says `word` at each recording.
struct Says(Log, &'static str);

impl crate::record::PassRecord for Says {
    fn stamp(&self, _image: &crate::record::ImageFacts) -> crate::record::Stamp {
        crate::record::Stamp(1)
    }

    fn record(
        &self,
        _ctx: &mut crate::record::PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), crate::record::RecordFault> {
        crate::nodes_tests::note(&self.0, self.1);
        Ok(())
    }
}

/// A clear of the window `texture`, read through the cell `version`, its code saying `word`
/// at each recording, stamped alike: the same declarations at each call.
fn same_clear(
    texture: t3dd_gpu::TextureId,
    version: &VersionCell,
    log: &Log,
    word: &'static str,
) -> PassSet {
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: version.clone(),
    });
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Says(Arc::clone(log), word)));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let (texture, _) = target(&device);
    let version = VersionCell::new();
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut me = attach(&scheduler);
    let slot = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot: {error}"));
    let take = |graphs: &mut RenderGraphs| {
        let graph = graphs
            .take_ready_graph(id)
            .unwrap_or_else(|| panic!("a graph"));
        let _ = scheduler.clear_graph(slot);
        if let Err(refused) = scheduler.install_graph(slot, graph) {
            panic!("installed: {}", refused.error);
        }
    };
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "old"))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    take(&mut graphs);
    run_once(&mut me, slot);
    run_once(&mut me, slot);
    assert_eq!(
        said(&log),
        ["old"],
        "recorded once, then its tape taken back"
    );
    let key = graphs.shape_key(id);
    let live_before = live(&device);
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "new"))
            .is_ok()
    );
    let report = serve_through(&mut graphs, &compiler, 1);
    assert_eq!(
        (report.compiled, report.codes_taken),
        (0, 1),
        "the same declarations"
    );
    assert_eq!(graphs.shape_key(id), key);
    assert_eq!(live(&device), live_before, "nothing made");
    take(&mut graphs);
    run_once(&mut me, slot);
    run_once(&mut me, slot);
    assert_eq!(
        said(&log),
        ["new"],
        "the new code records, its tape taken back after"
    );
    assert!(
        sink.deposit(id, same_clear(texture, &VersionCell::new(), &log, "new"))
            .is_ok()
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 2).compiled,
        1,
        "another cell"
    );
}

/// The clear of `same_clear`, its pass reading besides a texture nothing writes: refused at its
/// compilation (`render_graph.read_before_write`), its code saying `word`.
fn refused_clear(
    texture: t3dd_gpu::TextureId,
    version: &VersionCell,
    log: &Log,
    word: &'static str,
) -> PassSet {
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: version.clone(),
    });
    let ghost = builder.texture(
        name_key("ghost"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    let mut pass = builder.pass(name_key("clear"));
    pass.sample(ghost, ReadStage::Fragment, None);
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Says(Arc::clone(log), word)));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
}

/// A form A in place, a contribution B refused, then B deposited again with another code: B is
/// tried again and refused again, and its code never goes into the form of A, compiled from
/// other declarations; no code is said taken. Fault seen failing: the try of B kept as tried, B
/// deposited again taken for the declarations of the form in place, its code grafted onto the
/// passes of A of the same names — an image wrong without a sign.
#[test]
fn a_refused_contribution_deposited_again_is_never_grafted_onto_the_form_in_place() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let (texture, _) = target(&device);
    let version = VersionCell::new();
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "a"))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    assert!(
        sink.deposit(id, refused_clear(texture, &version, &log, "b"))
            .is_ok()
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 1).failed,
        1,
        "B refused"
    );
    assert!(
        sink.deposit(id, refused_clear(texture, &version, &log, "c"))
            .is_ok()
    );
    let report = serve_through(&mut graphs, &compiler, 2);
    assert_eq!(
        (report.codes_taken, report.failed),
        (0, 1),
        "B tried again and refused again, nothing grafted"
    );
    assert!(graphs.take_ready_graph(id).is_none(), "no new graph of A");
}

/// The footprints of the tests, held while `gate` is shut by the compilation that asks them, the
/// thread that asks noted: a compilation that lasts as long as the test wants.
struct HeldFootprints {
    gate: Arc<core::sync::atomic::AtomicBool>,
    entered: Arc<core::sync::atomic::AtomicBool>,
    thread: Arc<std::sync::Mutex<Option<std::thread::ThreadId>>>,
}

impl FootprintSource for HeldFootprints {
    fn footprint(&self, shape: &ResourceShape) -> Footprint {
        if !self.gate.load(core::sync::atomic::Ordering::Acquire) {
            if let Ok(mut thread) = self.thread.lock() {
                *thread = Some(std::thread::current().id());
            }
            self.entered
                .store(true, core::sync::atomic::Ordering::Release);
            t3dd_base::test_support::held_until(&self.gate);
        }
        Generous.footprint(shape)
    }
}

/// The outputs of the tests, their footprints read by `footprints`.
fn graphs_with(footprints: Arc<dyn FootprintSource + Send + Sync>) -> RenderGraphs {
    RenderGraphs::new(
        ModuleName("render_graph"),
        settings(),
        NonZeroUsize::MIN.saturating_add(3),
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        footprints,
        MonotonicClock::start(),
    )
}

/// The traits of the last work posted to `poster`.
fn last_traits(poster: &FakePoster) -> t3dd_module::JobTraits {
    poster
        .posted
        .last()
        .map(|posted| posted.traits)
        .unwrap_or_else(|| panic!("a work posted"))
}

/// Plays the work of `ticket` taken from `poster` and hands its end: what that did.
fn end_of(
    graphs: &mut RenderGraphs,
    poster: &mut FakePoster,
    ticket: t3dd_module::BackgroundTicket,
    compiler: &t3dd_tasks::GraphCompiler,
    now: u64,
) -> crate::graphs::ServeReport {
    let mut work = poster
        .take(ticket)
        .unwrap_or_else(|| panic!("the work of {ticket:?}"));
    work.run(false);
    graphs.compile_ended(ticket, CompileEnd::Finished(work), compiler, now)
}

/// Plays the last work posted to `poster` and hands its end: what that did.
fn end_last(
    graphs: &mut RenderGraphs,
    poster: &mut FakePoster,
    compiler: &t3dd_tasks::GraphCompiler,
    now: u64,
) -> crate::graphs::ServeReport {
    let ticket = last_ticket(poster);
    end_of(graphs, poster, ticket, compiler, now)
}

/// The ticket of the last work posted to `poster`.
fn last_ticket(poster: &FakePoster) -> t3dd_module::BackgroundTicket {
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let gate = Arc::new(core::sync::atomic::AtomicBool::new(true));
    let footprints = HeldFootprints {
        gate: Arc::clone(&gate),
        entered: Arc::default(),
        thread: Arc::default(),
    };
    let (entered, thread) = (
        Arc::clone(&footprints.entered),
        Arc::clone(&footprints.thread),
    );
    let mut graphs = graphs_with(Arc::new(footprints));
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let old = graphs.image(id).unwrap_or_else(|| panic!("a form"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    gate.store(false, core::sync::atomic::Ordering::Release);
    let opened = t3dd_base::test_support::Lift::releasing(&gate);
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    let mut poster = FakePoster::default();
    let report = graphs.serve(&compiler, 0, &mut poster);
    assert_eq!((report.compiled, report.posted), (0, 1), "posted, not made");
    let ticket = last_ticket(&poster);
    let mut work = poster.take(ticket).unwrap_or_else(|| panic!("the work"));
    let compiling = std::thread::spawn(move || {
        work.run(false);
        work
    });
    assert!(t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_RUN_LIMIT,
        t3dd_base::test_support::TEST_PAUSE,
        &mut || entered.load(core::sync::atomic::Ordering::Acquire),
    ));
    // The compilation held: the images leave with the old form, and the point of service posts
    // nothing more.
    for _ in 0..3 {
        run_once(&mut me, slot);
    }
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 0);
    assert!(
        graphs.take_ready_graph(id).is_none(),
        "no form before its end"
    );
    let read = |counter: &core::sync::atomic::AtomicU64| {
        counter.load(core::sync::atomic::Ordering::Relaxed)
    };
    assert_eq!(read(&old.counts.images), 4);
    assert_eq!(read(&old.counts.images_lost), 0);
    let held = old.bound().case(0, 0).is_some_and(|case| {
        case.bound.iter().all(|bound| match bound {
            crate::record::Bound::Texture { texture, .. } => device
                .resource(t3dd_gpu::DeviceObject::Texture(*texture))
                .is_none_or(|entry| !entry.retiring),
            crate::record::Bound::Buffer { .. } => true,
        })
    });
    assert!(held, "the objects of the old form held");
    drop(opened);
    let work = compiling
        .join()
        .unwrap_or_else(|_| panic!("the compilation ended"));
    let report = graphs.compile_ended(ticket, CompileEnd::Finished(work), &compiler, 0);
    assert_eq!(report.compiled, 1);
    assert!(graphs.take_ready_graph(id).is_some(), "the new graph ready");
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut poster = FakePoster::default();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    poster.start(last_ticket(&poster));
    for permille in [500, 600, 700] {
        assert!(
            sink.deposit(id, contribution(&device, &log, permille))
                .is_ok()
        );
        assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 0);
    }
    assert_eq!(poster.asked, 1, "one post");
    assert_eq!(poster.cancels.len(), 1, "its cancel at rest asked once");
    let facts = graphs
        .compilation(id, 0)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.state, crate::graphs::CompilationState::InFlight);
    assert!(facts.waiting.is_some(), "the last demand waits");
    // Its end: the demand waiting is posted at the point of service that follows.
    let _ = end_of(
        &mut graphs,
        &mut poster,
        facts.ticket.unwrap_or_else(|| panic!("a ticket")),
        &compiler,
        0,
    );
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
}

/// A new demand cancels by its ticket a compilation that has not begun: its form never comes into
/// place, and the new demand is posted. Fault seen failing: the cancel of another ticket; the work
/// before runs and its form comes into place.
#[test]
fn a_new_demand_cancels_an_idle_compilation_by_its_ticket() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut poster = FakePoster::default();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    let _ = graphs.serve(&compiler, 0, &mut poster);
    let first = last_ticket(&poster);
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    let _ = graphs.serve(&compiler, 0, &mut poster);
    assert_eq!(poster.cancels, [first], "cancelled by its own ticket");
    assert!(
        poster.posted.is_empty(),
        "the work before taken by its cancel"
    );
    let (ticket, work) = poster
        .cancelled
        .pop()
        .unwrap_or_else(|| panic!("the work cancelled"));
    let report = graphs.compile_ended(ticket, CompileEnd::Cancelled(work), &compiler, 0);
    assert_eq!(report.compiled, 0);
    assert!(
        graphs.image(id).is_none(),
        "the form cancelled never in place"
    );
    // The point of service the end calls posts the last demand.
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let report = end_last(&mut graphs, &mut poster, &compiler, 0);
    assert_eq!(report.compiled, 1);
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let footprints: Arc<dyn FootprintSource + Send + Sync> = Arc::new(Generous);
    let mut graphs = graphs_with(Arc::clone(&footprints));
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let before = graphs.image(id).map(|image| Arc::as_ptr(&image));
    let mut poster = FakePoster::default();
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    let _ = graphs.serve(&compiler, 0, &mut poster);
    assert!(sink.deposit(id, contribution(&device, &log, 700)).is_ok());
    let _ = graphs.serve(&compiler, 0, &mut poster);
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
    let report = graphs.compile_ended(ticket, CompileEnd::Cancelled(work), &compiler, 0);
    assert_eq!(report.compiled, 0);
    assert_eq!(graphs.image(id).map(|image| Arc::as_ptr(&image)), before);
    assert!(graphs.take_ready_graph(id).is_none());
    drop(poster);
    assert_eq!(Arc::strong_count(&footprints), 2, "the works let go");
}

/// A compilation cancelled by `module.background.cancel` keeps the form in place and is not
/// posted again of itself; a new demand posts it. Fault seen failing: the work cancelled by the
/// command posted again at once.
#[test]
fn a_cancel_by_command_keeps_the_form_until_a_new_demand() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let before = graphs.image(id).map(|image| Arc::as_ptr(&image));
    let mut poster = FakePoster::default();
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    let _ = graphs.serve(&compiler, 0, &mut poster);
    let ticket = last_ticket(&poster);
    let work = poster.take(ticket).unwrap_or_else(|| panic!("the work"));
    let _ = graphs.compile_ended(ticket, CompileEnd::Cancelled(work), &compiler, 0);
    for at in 1..=5 {
        assert_eq!(graphs.serve(&compiler, at, &mut poster).posted, 0);
    }
    assert_eq!(poster.asked, 1, "never posted again of itself");
    assert_eq!(graphs.image(id).map(|image| Arc::as_ptr(&image)), before);
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(
        graphs.serve(&compiler, 6, &mut poster).posted,
        1,
        "a new demand"
    );
}

/// An interrupted compilation keeps the form in place; its words are not posted again of
/// themselves, but a contribution deposited — even of equal declarations — posts them, and any
/// demand of other words posts at once; a demand that came during the flight is posted at its
/// end. Faults seen failing: the words posted again at `Interrupted`; every demand blocked after
/// it.
#[test]
fn an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let before = graphs.image(id).map(|image| Arc::as_ptr(&image));
    let mut poster = FakePoster::default();
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    let _ = graphs.serve(&compiler, 0, &mut poster);
    let ticket = last_ticket(&poster);
    let _ = poster.take(ticket);
    let _ = graphs.compile_ended(ticket, CompileEnd::Interrupted, &compiler, 0);
    for at in 1..=10 {
        assert_eq!(graphs.serve(&compiler, at, &mut poster).posted, 0);
    }
    assert_eq!(graphs.image(id).map(|image| Arc::as_ptr(&image)), before);
    // The same declarations deposited again: posted.
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(graphs.serve(&compiler, 11, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    let _ = poster.take(ticket);
    let _ = graphs.compile_ended(ticket, CompileEnd::Interrupted, &compiler, 11);
    // An extent past the capacity: other words, posted at once.
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([64, 64]);
    assert_eq!(graphs.serve(&compiler, 12, &mut poster).posted, 1);
    // A demand during the flight, of other words: posted at the end interrupted.
    let ticket = last_ticket(&poster);
    poster.start(ticket);
    extent.write([128, 128]);
    assert_eq!(graphs.serve(&compiler, 13, &mut poster).posted, 0);
    let _ = poster.take(ticket);
    let _ = graphs.compile_ended(ticket, CompileEnd::Interrupted, &compiler, 13);
    assert_eq!(graphs.serve(&compiler, 13, &mut poster).posted, 1);
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.compilations_interrupted, 3);
}

/// A new demand at each point of service, each compilation lasting three of them: the work
/// begun goes to its end and its form comes into place, the last demand posted after it. Fault
/// seen failing: the cancel of a work begun; no form comes in thirty points of service.
#[test]
fn steady_demands_never_starve_the_form() {
    const SERVICES: u32 = 30;
    const LASTS: u32 = 3;
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut poster = FakePoster::default();
    let mut posted_at = 0;
    let mut forms = 0;
    for service in 0..SERVICES {
        let now = u64::from(service);
        assert!(
            sink.deposit(id, contribution(&device, &log, 100 + service * 10))
                .is_ok()
        );
        if graphs.serve(&compiler, now, &mut poster).posted > 0 {
            posted_at = service;
            // Its step begins at once.
            poster.start(last_ticket(&poster));
        }
        if let Some(flight) = poster.posted.last().map(|posted| posted.ticket)
            && service == posted_at + LASTS
        {
            forms += end_of(&mut graphs, &mut poster, flight, &compiler, now).compiled;
            if graphs.serve(&compiler, now, &mut poster).posted > 0 {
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [200, 200], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut poster = FakePoster::default();
    let mut posted = |graphs: &mut RenderGraphs, now: u64| {
        assert_eq!(graphs.serve(&compiler, now, &mut poster).posted, 1);
        let priority = last_traits(&poster).priority;
        let _ = end_last(graphs, &mut poster, &compiler, now);
        priority
    };
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(posted(&mut graphs, 0), Interactive, "a new output");
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([400, 400]);
    assert_eq!(posted(&mut graphs, 0), Interactive, "past the capacity");
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(
        posted(&mut graphs, 0),
        Interactive,
        "a contribution changed"
    );
    graphs.apply_settings(GraphSettings {
        order: OrderMode::Declared,
        ..settings()
    });
    assert_eq!(posted(&mut graphs, 0), Interactive, "a setting of shape");
    extent.write([64, 64]);
    let mut idle = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 10, &mut idle).posted, 0, "its wait");
    assert_eq!(
        posted(&mut graphs, 2_000),
        Normal,
        "the capacity given back"
    );
    extent.write([16, 16]);
    assert_eq!(
        graphs.serve(&compiler, 3_000, &mut idle).posted,
        0,
        "its wait"
    );
    assert!(sink.deposit(id, contribution(&device, &log, 700)).is_ok());
    assert_eq!(posted(&mut graphs, 5_000), Interactive, "two causes");
}

/// Every case of the module taken while one of its works is in flight: no delay is armed and no
/// post is tried before an end; the demand is posted at the point of service that follows the
/// end. Fault seen failing: a delay armed while a work is in flight, a post tried at each point of
/// service.
#[test]
fn a_busy_module_posts_again_at_its_next_service() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let first = open(&mut graphs, &device, "first", [16, 16], &log);
    let second = open(&mut graphs, &device, "second", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut poster = FakePoster::default();
    assert!(
        sink.deposit(first, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let flight = last_ticket(&poster);
    poster.refuse = Some(t3dd_module::codes::BACKGROUND_BUSY);
    assert!(
        sink.deposit(second, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 0);
    assert_eq!(poster.asked, 2);
    assert_eq!(
        graphs.next_due(),
        None,
        "no delay while a work is in flight"
    );
    for at in 2..=5 {
        let _ = graphs.serve(&compiler, at, &mut poster);
    }
    assert_eq!(poster.asked, 2, "no post tried before an end");
    poster.refuse = None;
    let _ = end_of(&mut graphs, &mut poster, flight, &compiler, 6);
    assert_eq!(graphs.serve(&compiler, 6, &mut poster).posted, 1);
    let facts = graphs
        .output_facts(second)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.compilations_refused_to_post, 1);
}

/// Every case of the module taken by the works of a life that ended, none of its own in flight:
/// the demand waits `render_graph.compile.retry_after_ms`, then is posted again, one post per
/// delay. Fault seen failing: no delay armed; the demand never posted again.
#[test]
fn cases_held_by_an_ended_life_are_waited_by_the_retry_delay() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let mut poster = FakePoster {
        refuse: Some(t3dd_module::codes::BACKGROUND_BUSY),
        ..FakePoster::default()
    };
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = graphs.serve(&compiler, 100, &mut poster);
    let delay = settings().retry_after_ns;
    assert_eq!(graphs.next_due(), Some(100 + delay));
    let _ = graphs.serve(&compiler, 100 + delay / 2, &mut poster);
    assert_eq!(poster.asked, 1, "one post per delay");
    poster.refuse = None;
    assert_eq!(graphs.serve(&compiler, 100 + delay, &mut poster).posted, 1);
}

/// The reserve of the jobs full: the demand is posted again past the delay, without a
/// contribution. Fault seen failing: no delay armed; the demand never posted again.
#[test]
fn a_full_job_table_posts_again_after_the_retry_delay() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let mut poster = FakePoster {
        refuse: Some(t3dd_tasks::codes::JOB_TABLE_FULL),
        ..FakePoster::default()
    };
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = graphs.serve(&compiler, 0, &mut poster);
    let due = graphs.next_due().unwrap_or_else(|| panic!("a delay armed"));
    let facts = graphs
        .compilation(id, 0)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.state, crate::graphs::CompilationState::Waiting);
    assert_eq!(facts.refused, Some(t3dd_tasks::codes::JOB_TABLE_FULL));
    poster.refuse = None;
    assert_eq!(graphs.serve(&compiler, due, &mut poster).posted, 1);
}

/// A scheduler that stops refuses the post: the demand is dropped, never asked again, the form
/// kept. Fault seen failing: a delay armed for `task.stopping`.
#[test]
fn a_stopping_scheduler_is_never_asked_again() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let mut poster = FakePoster {
        refuse: Some(t3dd_tasks::codes::STOPPING),
        ..FakePoster::default()
    };
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = graphs.serve(&compiler, 0, &mut poster);
    assert_eq!(graphs.next_due(), None);
    for at in 1..=5 {
        let _ = graphs.serve(&compiler, at * 1_000, &mut poster);
    }
    assert_eq!(poster.asked, 1, "never asked again");
}

/// Past the cap of the works of the module, the outputs that wait are posted by priority, then by
/// the age of their wait, never by their place. Fault seen failing: the posts in the order of the
/// places.
#[test]
fn outputs_past_the_cap_take_their_turn_by_priority_then_age() {
    const CAP: usize = 16;
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(32);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    // An output whose capacity is given back: a demand `Normal`, the oldest.
    let shrinking = open(&mut graphs, &device, "shrinking", [200, 200], &log);
    assert!(
        sink.deposit(shrinking, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let mut poster = FakePoster {
        cap: Some(CAP),
        ..FakePoster::default()
    };
    for at in 0..CAP {
        let id = open(&mut graphs, &device, &format!("full{at}"), [16, 16], &log);
        assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    }
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 16);
    graphs
        .extent_handle(shrinking)
        .unwrap_or_else(|error| panic!("the extent: {error}"))
        .write([64, 64]);
    let _ = graphs.serve(&compiler, 10, &mut poster);
    let _ = graphs.serve(&compiler, 2_000, &mut poster);
    // Three new outputs, opened in one order, asking in the other.
    let late: Vec<_> = ["x", "y", "z"]
        .iter()
        .map(|name| open(&mut graphs, &device, name, [16, 16], &log))
        .collect();
    for (at, id) in (3_000_u64..).zip(late.iter().rev()) {
        assert!(
            sink.deposit(*id, contribution(&device, &log, 1_000))
                .is_ok()
        );
        let _ = graphs.serve(&compiler, at, &mut poster);
    }
    let mut order = Vec::new();
    for at in 4_000..4_004_u64 {
        let ended = poster.posted[0].ticket;
        let _ = end_of(&mut graphs, &mut poster, ended, &compiler, at);
        assert_eq!(graphs.serve(&compiler, at, &mut poster).posted, 1);
        let next = late
            .iter()
            .chain(core::iter::once(&shrinking))
            .copied()
            .find(|id| {
                !order.contains(id)
                    && graphs.compilation(*id, at).is_some_and(|facts| {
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let small = open(&mut graphs, &device, "small", [16, 16], &log);
    let large = open(&mut graphs, &device, "large", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(small, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let mut poster = FakePoster::default();
    assert!(
        sink.deposit(large, contribution(&device, &log, 4_000))
            .is_ok()
    );
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let report = end_last(&mut graphs, &mut poster, &compiler, 0);
    assert_eq!(report.arenas, 1, "the arena grows for the large output");
    let report = graphs.serve(&compiler, 0, &mut poster);
    assert_eq!(
        (report.posted, report.rebound),
        (0, 1),
        "bound again, not compiled"
    );
    assert_eq!(poster.asked, 1);
    assert!(
        graphs.take_ready_graph(small).is_some(),
        "a new graph on the new heaps"
    );
}

/// A contribution deposited during the flight with the same declarations: the form that arrives
/// takes its code, never the code of before the post. Fault seen failing: the form that arrives
/// with the code of before the post.
#[test]
fn a_code_deposited_during_the_flight_enters_with_the_form() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let (texture, _) = target(&device);
    let version = VersionCell::new();
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    let mut poster = FakePoster::default();
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "old"))
            .is_ok()
    );
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    poster.start(last_ticket(&poster));
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "new"))
            .is_ok()
    );
    assert_eq!(
        graphs.serve(&compiler, 1, &mut poster).posted,
        0,
        "the same declarations"
    );
    assert_eq!(end_last(&mut graphs, &mut poster, &compiler, 1).compiled, 1);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    assert_eq!(said(&log), ["new"]);
}

/// A scene drawn into a transient, its code saying `word`, then copied into the window `texture`
/// read through `version`: the same declarations at each call, a form on the arena of its device.
fn same_scene(
    texture: t3dd_gpu::TextureId,
    version: &VersionCell,
    log: &Log,
    word: &'static str,
) -> PassSet {
    let (mut builder, out) = into_window(ImportedTexture::Fixed {
        texture,
        version: version.clone(),
    });
    let scene = builder.texture(
        name_key("scene"),
        &DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba8Unorm,
            mips: 1,
            layers: 1,
            samples: 1,
        },
    );
    let mut pass = builder.pass(name_key("draw"));
    pass.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Says(Arc::clone(log), word)));
    let mut pass = builder.pass(name_key("show"));
    pass.copy_from(DeclaredResource::Texture(scene));
    pass.copy_to(DeclaredResource::Texture(out));
    pass.record(Box::new(Says(Arc::clone(log), "show")));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("declared: {error}"))
}

/// A contribution deposited again with the same declarations at the point of service where the
/// arena of its device changed: the form in place is bound again on the new heaps with the new
/// code, and the code taken is counted. Fault seen failing: the code skipped when the form is
/// bound again, the old code left running.
#[test]
fn a_code_deposited_as_the_arena_changes_is_bound_again_with_it() {
    let (scheduler, device) = reference();
    let (log, large_log): (Log, Log) = (Arc::default(), Arc::default());
    let mut graphs = graphs(4);
    let small = open(&mut graphs, &device, "small", [16, 16], &log);
    let large = open(&mut graphs, &device, "large", [16, 16], &large_log);
    let (texture, _) = target(&device);
    let version = VersionCell::new();
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(small, same_scene(texture, &version, &log, "old"))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(small);
    let mut poster = FakePoster::default();
    assert!(
        sink.deposit(large, contribution(&device, &large_log, 4_000))
            .is_ok()
    );
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    assert_eq!(end_last(&mut graphs, &mut poster, &compiler, 0).arenas, 1);
    assert!(
        sink.deposit(small, same_scene(texture, &version, &log, "new"))
            .is_ok()
    );
    let report = graphs.serve(&compiler, 0, &mut poster);
    assert_eq!(
        (report.posted, report.rebound, report.codes_taken),
        (0, 1, 1),
        "bound again with the code deposited"
    );
    let graph = graphs
        .take_ready_graph(small)
        .unwrap_or_else(|| panic!("a graph"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    assert_eq!(said(&log), ["new", "show"]);
}

/// A contribution deposited again with the same declarations while a compilation of other words
/// is in flight goes to the form in place at once: that compilation interrupted, the new code
/// stays. Fault seen failing: the code left to the flight alone, lost when it is interrupted.
#[test]
fn a_code_deposited_during_a_flight_of_other_words_goes_to_the_form_in_place() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let (texture, _) = target(&device);
    let version = VersionCell::new();
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "old"))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([400, 400]);
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    poster.start(ticket);
    assert!(
        sink.deposit(id, same_clear(texture, &version, &log, "new"))
            .is_ok()
    );
    assert_eq!(
        graphs.serve(&compiler, 2, &mut poster).codes_taken,
        1,
        "the code goes to the form in place during the flight"
    );
    let _ = poster.take(ticket);
    let _ = graphs.compile_ended(ticket, CompileEnd::Interrupted, &compiler, 3);
    let graph = graphs
        .take_ready_graph(id)
        .unwrap_or_else(|| panic!("a graph"));
    let mut me = attach(&scheduler);
    let slot = install(&scheduler, graph);
    run_once(&mut me, slot);
    assert_eq!(said(&log), ["new"]);
}

/// The shape goes back to the form in place during a flight: the flight is cancelled at rest,
/// or, begun, its form is let go at its end; nothing is posted again. Fault seen failing: the
/// stale form put in place, then a compilation posted again to come back.
#[test]
fn a_flight_the_shape_went_back_from_is_cancelled_or_let_go() {
    for begun in [false, true] {
        let (scheduler, device) = reference();
        let log: Log = Arc::default();
        let mut graphs = graphs(4);
        let id = open(&mut graphs, &device, "window", [16, 16], &log);
        let compiler = scheduler.graph_compiler();
        assert!(
            graphs
                .sink()
                .deposit(id, contribution(&device, &log, 1_000))
                .is_ok()
        );
        assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
        let _ = graphs.take_ready_graph(id);
        let extent = graphs
            .extent_handle(id)
            .unwrap_or_else(|error| panic!("the extent: {error}"));
        extent.write([400, 400]);
        let mut poster = FakePoster::default();
        assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 1);
        let ticket = last_ticket(&poster);
        if begun {
            poster.start(ticket);
        }
        extent.write([16, 16]);
        assert_eq!(graphs.serve(&compiler, 2, &mut poster).posted, 0);
        assert_eq!(poster.cancels, [ticket], "its cancel at rest asked once");
        let report = if begun {
            end_last(&mut graphs, &mut poster, &compiler, 3)
        } else {
            let (_, work) = poster
                .cancelled
                .pop()
                .unwrap_or_else(|| panic!("the work cancelled"));
            graphs.compile_ended(ticket, CompileEnd::Cancelled(work), &compiler, 3)
        };
        assert_eq!(report.compiled, 0, "the stale form never comes into place");
        assert!(graphs.take_ready_graph(id).is_none());
        let facts = graphs
            .output_facts(id)
            .unwrap_or_else(|| panic!("the output"));
        assert_eq!(
            (facts.compilations_cancelled, facts.compilations_stale),
            if begun { (0, 1) } else { (1, 0) },
            "every flight counted"
        );
        assert_eq!(
            graphs.serve(&compiler, 4, &mut poster).posted,
            0,
            "nothing posted again"
        );
    }
}

/// A capacity too large is given back after its wait even when forms of the same capacity come
/// meanwhile, at a steady pace. Fault seen failing: the wait begun again at each new form, the
/// memory never given back.
#[test]
fn steady_changes_never_keep_a_capacity_too_large() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [200, 200], &log);
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    let compiler = scheduler.graph_compiler();
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([64, 64]);
    assert_eq!(serve_through(&mut graphs, &compiler, 10).compiled, 0);
    let capacity = |graphs: &RenderGraphs| {
        graphs
            .image(id)
            .map(|image| image.form().capacity())
            .unwrap_or_default()
    };
    let large = capacity(&graphs);
    // Another contribution within the wait: a form of the same capacity.
    assert!(sink.deposit(id, contribution(&device, &log, 500)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 500).compiled, 1);
    assert_eq!(
        capacity(&graphs),
        large,
        "the same capacity during the wait"
    );
    assert_eq!(
        serve_through(&mut graphs, &compiler, 1_200).compiled,
        1,
        "made smaller once the first wait is over"
    );
    assert!(capacity(&graphs)[0] < large[0], "{:?}", capacity(&graphs));
}

/// A work finished without its form — its task cancelled by the scheduler before its step —
/// counts as interrupted, keeps the form in place and the time of the last compilation, and its
/// words are not posted again of themselves. Fault seen failing: nothing counted, the time of the
/// last compilation written as 0.
#[test]
fn a_compilation_finished_without_its_form_counts_as_interrupted() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(sink.deposit(id, contribution(&device, &log, 1_000)).is_ok());
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let last_ns = graphs
        .output_facts(id)
        .map(|facts| facts.last_compile_ns)
        .unwrap_or_default();
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([400, 400]);
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    let mut work = poster
        .take(ticket)
        .unwrap_or_else(|| panic!("the work posted"));
    work.run(true);
    let report = graphs.compile_ended(ticket, CompileEnd::Finished(work), &compiler, 2);
    assert_eq!(report.compiled, 0);
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(
        (facts.compilations_interrupted, facts.last_compile_ns),
        (1, last_ns)
    );
    assert!(graphs.image(id).is_some(), "the form in place stays");
    assert_eq!(graphs.serve(&compiler, 3, &mut poster).posted, 0);
}

/// A compilation cancelled by the command and ended without a board of the outputs is noted as
/// interrupted, never posted again of itself. Fault seen failing: its words posted again at the
/// next point of service.
#[test]
fn a_cancel_by_command_without_a_board_is_not_posted_again() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    let work = poster
        .take(ticket)
        .unwrap_or_else(|| panic!("the work posted"));
    graphs.let_go_compilation(ticket, CompileEnd::Cancelled(work));
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 0);
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.compilations_cancelled, 1);
}

/// A post refused for good keeps its code in the status of the output, at rest. Fault seen
/// failing: the code gone with the demand, the status idle without it.
#[test]
fn the_code_of_a_final_refusal_stays_in_the_status() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let mut poster = FakePoster {
        refuse: Some(t3dd_tasks::codes::STOPPING),
        ..FakePoster::default()
    };
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = graphs.serve(&compiler, 0, &mut poster);
    let facts = graphs
        .compilation(id, 1)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.state, crate::graphs::CompilationState::Idle);
    assert_eq!(facts.refused, Some(t3dd_tasks::codes::STOPPING));
}

/// A refusal for the reserve counts only the output whose post was refused; the outputs that wait
/// behind it count nothing. Fault seen failing: every output due counted.
#[test]
fn a_refusal_counts_only_the_output_refused() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let first = open(&mut graphs, &device, "first", [16, 16], &log);
    let second = open(&mut graphs, &device, "second", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(first, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert!(
        sink.deposit(second, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let mut poster = FakePoster {
        refuse: Some(t3dd_tasks::codes::JOB_TABLE_FULL),
        ..FakePoster::default()
    };
    let _ = graphs.serve(&compiler, 0, &mut poster);
    assert_eq!(poster.asked, 1);
    let refused = |id| {
        graphs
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
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(8);
    let closed = open(&mut graphs, &device, "closed", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    let sink = graphs.sink();
    assert!(
        sink.deposit(closed, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let mut poster = FakePoster {
        cap: Some(1),
        ..FakePoster::default()
    };
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    poster.start(ticket);
    assert!(graphs.close_output(closed).is_ok());
    let other = open(&mut graphs, &device, "other", [16, 16], &log);
    assert!(
        sink.deposit(other, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let _ = graphs.serve(&compiler, 1, &mut poster);
    assert_eq!(poster.asked, 2, "refused for the cases");
    assert_eq!(graphs.next_due(), None, "waited by the end of the orphan");
    let _ = poster.take(ticket);
    let _ = graphs.compile_ended(ticket, CompileEnd::Interrupted, &compiler, 2);
    assert_eq!(graphs.serve(&compiler, 2, &mut poster).posted, 1);
}

/// A refusal of a compilation whose shape went back to the form in place during its flight
/// answers words no one asks any more: let go and counted stale, never said nor noted. Fault seen
/// failing: the stale refusal said, counted refused, its words noted.
#[test]
fn a_stale_refusal_is_let_go_and_counted() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let _ = graphs.take_ready_graph(id);
    // One pass at most: the two passes of the contribution are refused.
    let mut narrow = settings();
    narrow.limit_passes = 1;
    graphs.apply_settings(narrow);
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 1);
    poster.start(last_ticket(&poster));
    graphs.apply_settings(settings());
    assert_eq!(graphs.serve(&compiler, 2, &mut poster).posted, 0);
    let _ = graphs.take_said().count();
    let report = end_last(&mut graphs, &mut poster, &compiler, 3);
    assert_eq!((report.compiled, report.failed), (0, 0));
    assert_eq!(graphs.take_said().count(), 0, "nothing said");
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!((facts.refused, facts.compilations_stale), (0, 1));
    assert!(graphs.image(id).is_some(), "the form in place stays");
}

/// The code of a refused post stands while its demand does: once the form in place answers the
/// shape again, the status shows none. Fault seen failing: the code of a refusal kept after its
/// demand went away.
#[test]
fn a_refusal_answered_by_the_form_in_place_no_longer_stands() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([400, 400]);
    let mut poster = FakePoster {
        refuse: Some(t3dd_tasks::codes::JOB_TABLE_FULL),
        ..FakePoster::default()
    };
    let _ = graphs.serve(&compiler, 1, &mut poster);
    let refused = |graphs: &RenderGraphs| graphs.compilation(id, 2).and_then(|facts| facts.refused);
    assert_eq!(refused(&graphs), Some(t3dd_tasks::codes::JOB_TABLE_FULL));
    extent.write([16, 16]);
    let _ = graphs.serve(&compiler, 2, &mut poster);
    assert_eq!(refused(&graphs), None);
}

/// A compilation finished without its form and ended without a board of the outputs counts as
/// interrupted, and is not posted again of itself. Fault seen failing: its words posted again at
/// the next point of service.
#[test]
fn a_work_without_its_form_and_without_a_board_is_not_posted_again() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    let mut work = poster
        .take(ticket)
        .unwrap_or_else(|| panic!("the work posted"));
    work.run(true);
    graphs.let_go_compilation(ticket, CompileEnd::Finished(work));
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 0);
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.compilations_interrupted, 1);
}

/// A post refused for good keeps its code when the shape then goes back to the form in place:
/// its demand went already, and the refusal still stands. Fault seen failing: the code cleared by
/// the form in place answering the shape.
#[test]
fn a_final_refusal_stays_when_the_shape_goes_back() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([400, 400]);
    let mut poster = FakePoster {
        refuse: Some(t3dd_tasks::codes::STOPPING),
        ..FakePoster::default()
    };
    let _ = graphs.serve(&compiler, 1, &mut poster);
    extent.write([16, 16]);
    let _ = graphs.serve(&compiler, 2, &mut poster);
    assert_eq!(
        graphs.compilation(id, 3).and_then(|facts| facts.refused),
        Some(t3dd_tasks::codes::STOPPING)
    );
}

/// A post refused for the cases goes with its demand when the shape goes back to words already
/// tried: no demand waits, so no refusal stands. Fault seen failing: the code kept because neither
/// the form in place nor a flight answers those words.
#[test]
fn a_refusal_goes_with_its_demand_back_to_words_tried() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    assert_eq!(serve_through(&mut graphs, &compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    // The words of 400: tried, interrupted.
    extent.write([400, 400]);
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    let _ = poster.take(ticket);
    let _ = graphs.compile_ended(ticket, CompileEnd::Interrupted, &compiler, 2);
    // The words of 800: refused for the cases.
    extent.write([800, 800]);
    poster.refuse = Some(t3dd_module::codes::BACKGROUND_BUSY);
    let _ = graphs.serve(&compiler, 3, &mut poster);
    let refused = |graphs: &RenderGraphs| graphs.compilation(id, 4).and_then(|facts| facts.refused);
    assert_eq!(refused(&graphs), Some(t3dd_module::codes::BACKGROUND_BUSY));
    extent.write([400, 400]);
    let _ = graphs.serve(&compiler, 4, &mut poster);
    assert_eq!(refused(&graphs), None);
}

/// A form finished while no board of the outputs is there is let go, counted, the time it took
/// kept, and its demand posted again at the next point of service. Fault seen failing: nothing
/// counted, the time of the compilation lost.
#[test]
fn a_form_without_a_board_is_counted_let_go() {
    let (scheduler, device) = reference();
    let log: Log = Arc::default();
    let mut graphs = graphs(4);
    let id = open(&mut graphs, &device, "window", [16, 16], &log);
    let compiler = scheduler.graph_compiler();
    assert!(
        graphs
            .sink()
            .deposit(id, contribution(&device, &log, 1_000))
            .is_ok()
    );
    let mut poster = FakePoster::default();
    assert_eq!(graphs.serve(&compiler, 0, &mut poster).posted, 1);
    let ticket = last_ticket(&poster);
    let mut work = poster
        .take(ticket)
        .unwrap_or_else(|| panic!("the work posted"));
    work.run(false);
    graphs.let_go_compilation(ticket, CompileEnd::Finished(work));
    let facts = graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(facts.compilations_let_go, 1);
    assert!(facts.last_compile_ns > 0, "the time it took kept");
    assert_eq!(graphs.serve(&compiler, 1, &mut poster).posted, 1);
}
