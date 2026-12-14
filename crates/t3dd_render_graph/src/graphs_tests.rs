//! The tests of the outputs and their point of service on the reference backend
//! (`docs/design/render-graph.md` §3.3, §3.7, §3.9, §3.10, §12), each named by the fault it
//! catches.

use core::num::NonZeroUsize;
use core::sync::atomic::AtomicU64;
use std::sync::Arc;

use t3dd_base::ModuleName;
use t3dd_base::test_support::name_key;
use t3dd_gpu::{GpuDevice, LoadAction, StoreAction, TextureFormat};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use crate::compile::{Footprint, FootprintSource, OrderMode, ResourceShape};
use crate::declare::{
    ContributionId, DeclaredResource, DeclaredTextureDesc, Extent, ImportedTexture, PassSet,
    PassSetBuilder, ReadStage, Use,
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
    }
}

/// The outputs of the tests, their contributions through a queue of `places`.
fn graphs(places: usize) -> RenderGraphs {
    RenderGraphs::new(
        ModuleName("render_graph"),
        settings(),
        NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN),
        t3dd_alloc::declare_account("render_graph.tests")
            .unwrap_or_else(|error| panic!("an account: {error:?}")),
        Some(Box::new(Generous)),
    )
}

/// A scene drawn into a transient of the output's extent, copied into the window: two passes.
fn contribution(device: &GpuDevice, log: &Log, permille: u32) -> PassSet {
    let (texture, _) = target(device);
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
fn open(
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
        graphs.serve(&compiler, 0).compiled,
        1,
        "{:?}",
        graphs.failure(id)
    );
    assert_eq!(
        graphs.serve(&compiler, 0).compiled,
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
    assert_eq!(graphs.serve(&compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([40, 70]);
    assert_eq!(
        graphs.serve(&compiler, 0).compiled,
        0,
        "under the headroom of an eighth"
    );
    extent.write([200, 64]);
    assert_eq!(graphs.serve(&compiler, 0).compiled, 1, "past the capacity");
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
    let _ = graphs.serve(&compiler, 0);
    let counted = allocation_counter::measure(|| {
        let report = graphs.serve(&compiler, 0);
        assert_eq!(report.compiled, 0);
    });
    assert_eq!(counted.count_total, 0);
}

/// A second output whose transients need more than the arena of the device holds makes it
/// anew; the first output is bound again on it at the next service, its kept tapes given up
/// with its old form. Fault seen failing: the first output left on the heap given back.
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
    assert_eq!(graphs.serve(&compiler, 0).arenas, 1);
    let before = graphs.image(small).map(|image| Arc::as_ptr(&image));
    assert!(
        graphs
            .sink()
            .deposit(large, contribution(&device, &log, 4_000))
            .is_ok()
    );
    let report = graphs.serve(&compiler, 0);
    assert_eq!(report.arenas, 1, "the arena grows for the large output");
    let report = graphs.serve(&compiler, 0);
    assert_eq!(
        report.compiled, 1,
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
    assert_eq!(graphs.serve(&compiler, 0).compiled, 1);
    let extent = graphs
        .extent_handle(id)
        .unwrap_or_else(|error| panic!("the extent: {error}"));
    extent.write([64, 64]);
    assert_eq!(
        graphs.serve(&compiler, 10).compiled,
        0,
        "kept during its wait"
    );
    assert!(
        graphs.next_due().is_some(),
        "the module asks to be served after the wait"
    );
    assert_eq!(
        graphs.serve(&compiler, 2_000).compiled,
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
    assert_eq!(graphs.serve(&compiler, 0).arenas, 1);
    assert!(graphs.close_output(id).is_ok());
    assert_eq!(
        graphs.serve(&compiler, 10).arenas_released,
        0,
        "kept during its wait"
    );
    assert_eq!(graphs.serve(&compiler, 5_000).arenas_released, 1);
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
        graphs.serve(&compiler, 0).compiled,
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
        u64::from(neutral.0),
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
                | crate::record::Bound::Buffer { index, .. } => *index != neutral,
            }),
            "the neutral texture is none of the form's"
        );
    }
}
