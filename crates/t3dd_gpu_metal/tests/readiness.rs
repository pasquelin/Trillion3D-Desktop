//! `readiness_requests_the_next_image` (`docs/design/gpu.md` §3.8, amendment 27 line 2 (b),
//! amendment 47 line 6), on the card: an editor at rest, the module `gpu` installed by a host
//! whose service points lend the board of the outputs, a stage drawn only when the system asks
//! it; a texture of its own allocation made off the image, read `AwaitingResidency`; then,
//! without any other request, one service point of the module and one image, where the texture
//! is ready. Skipped on a machine without an adapter at the floor.
//!
//! Faults seen failing: `request_all` not called when the note of the service point says
//! `made_ready` (no image comes, the test waits for it until its bound); `request_all` called at
//! every service point (an image comes at rest).

// On the systems of Apple, where the realization of Metal is; and with the debug assertions, the
// barrier of the aids of the tests of the host of the modules: the profile `bridge-alloc`, which
// turns them off to count the allocations, builds this program empty.
#![cfg(all(
    debug_assertions,
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    )
))]

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use t3dd_base::{HostKind, HostSet, KnownModule, MonotonicClock, NameKey, NanoDuration, Nanos};
use t3dd_command::test_support::test_registry_builder;
use t3dd_command::{Capabilities, HostFacts};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, ImageReport, ImageRequest, NoServices,
    OutputBoard, OutputStage, ParkWaiter,
};
use t3dd_gpu::{
    GpuDevice, GpuHeapSettings, GpuModule, ImageAccess, MemoryKind, ResourceState, TextureDesc,
    TextureFormat, TextureId, TextureUsage, module_device,
};
use t3dd_module::test_support::{self, PrepareGiven, host_values, present_module, types_of};
use t3dd_module::{
    ChangeCause, ModuleHost, ModuleState, PresentModule, ServeLent, ServeReport, ServiceContext,
};
use t3dd_settings::{FactSet, PublishedCopies, SettingSetValue};
use t3dd_tasks::{AttachedRole, CoreOccupancy, ExclusiveOutcome, GraphSlot, GraphSpec, Scheduler};
use t3dd_topology::test_support::one_level_machine;

/// The module `gpu` on the realization of Metal alone.
static MODULE: GpuModule = GpuModule::new(&[t3dd_gpu_metal::REALIZATION], None);
static PRESENT: PresentModule =
    present_module("gpu", &[], HostSet::of(&[HostKind::Editor]), &MODULE);

/// The directory of the test: no module beyond the one present.
static DIRECTORY: &[KnownModule] = &[];

/// Fixed (test): the bound of a wait for what must come; only a fault reaches it.
const WAIT_LIMIT: Duration = Duration::from_secs(10);
/// Fixed (test): the threads of their own the host gives its modules.
const MAX_DEDICATED_THREADS: usize = 8;
/// Fixed (test): the cores of the machine of the scheduler.
const CORES: u16 = 8;
/// Fixed (test): the side of a texture past the threshold of an allocation of its own.
const SIDE: u32 = 256;
/// Fixed (test): the bytes past which a texture takes an allocation of its own.
const DEDICATED_MIN_BYTES: u64 = 64 << 10;
/// Fixed (test): the waits of the conductor a window of precision reads.
const WINDOW: NonZeroUsize = NonZeroUsize::MIN;
/// Fixed (test): the service points of the module at rest.
const REST_POINTS: u32 = 4;
/// Fixed (test): the cycles of the conductor after each service point at rest.
const CYCLES_PER_REST_POINT: u32 = 4;
/// Fixed (test): the bound of the wait of the tool for a service point.
const WAIT_SERVICE: NanoDuration = NanoDuration(5_000_000_000);
/// Fixed (test): one image period at rest between two cycles.
const PERIOD: NanoDuration = NanoDuration(8_333_333);
/// Fixed (test): the track of the test.
const TRACK: t3dd_base::TrackId = t3dd_base::TrackId::from_raw(0);

/// A stage drawn only when the system asks it: an editor at rest.
struct OnDemand {
    graph: GraphSlot,
    pending: bool,
}

impl OutputStage for OnDemand {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        core::mem::take(&mut self.pending).then_some(ImageRequest {
            redraw: true,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        self.pending.then_some(Nanos(0))
    }

    fn rate(&self) -> Option<t3dd_base::Rate> {
        None
    }

    fn graph(&self) -> GraphSlot {
        self.graph
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn system_image_requested(&mut self) {
        self.pending = true;
    }
}

/// What the images saw: their count, and the state of the texture in the last.
#[derive(Default)]
struct Seen {
    images: AtomicU64,
    state: Mutex<Option<ResourceState>>,
    texture: Mutex<Option<(ImageAccess, TextureId)>>,
}

/// The context of a service of the module on `world`, lending `board`.
fn context<'w>(world: &'w mut World, board: &'w OutputBoard) -> ServiceContext<'w> {
    ServiceContext {
        track: TRACK,
        world,
        output: Some(board),
    }
}

/// One service point of `host` on `world`, its context lending `board`.
fn serve(host: &mut ModuleHost, world: &mut World, board: &OutputBoard) -> ServeReport {
    let wanted = host.board().wanted_generation();
    host.graphs_in_force(wanted);
    host.serve(
        &mut context(world, board),
        ServeLent {
            settings: None,
            budget: None,
        },
    )
}

/// One service point of the module of the device `weak`, asked as a tool asks it
/// (`wait_service_point`, on a thread of its own) while the host serves.
fn service_point(
    weak: &std::sync::Weak<GpuDevice>,
    host: &mut ModuleHost,
    world: &mut World,
    board: &OutputBoard,
) {
    let asker = weak.clone();
    let served = std::thread::spawn(move || {
        asker
            .upgrade()
            .is_some_and(|device| device.wait_service_point(WAIT_SERVICE) == Ok(true))
    });
    let start = Instant::now();
    while !served.is_finished() && start.elapsed() < WAIT_LIMIT {
        serve(host, world, board);
        std::thread::yield_now();
    }
    assert!(
        served.join().unwrap_or(false),
        "a service point of the module"
    );
}

#[test]
fn readiness_requests_the_next_image() {
    let topology = one_level_machine(CORES);
    let scheduler = Scheduler::start(&t3dd_tasks::test_support::test_config(), &topology)
        .unwrap_or_else(|error| panic!("the scheduler: {error}"));
    let attached = scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("the conductor attached: {error}"));
    let waiter = Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), WINDOW));
    let mut conductor = FrameConductor::new(
        &FrameSettings::default(),
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
    )
    .unwrap_or_else(|error| panic!("the conductor: {error}"));
    let board = conductor.output_board();
    // The module, every texture past the low bound taking an allocation of its own.
    let heap = GpuHeapSettings {
        dedicated_min_bytes: Some(DEDICATED_MIN_BYTES),
        dedicated_min_permille: 1,
        ..GpuHeapSettings::default()
    };
    let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(heap)];
    let mut builder = test_registry_builder(
        DIRECTORY,
        HostFacts {
            capabilities: Capabilities::GPU,
            ..HostFacts::for_tests()
        },
    );
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[&PRESENT],
        DIRECTORY,
        host_values(MAX_DEDICATED_THREADS),
        clock,
    )
    .unwrap_or_else(|error| panic!("the host: {error}"));
    for (_, declared) in host.declarations() {
        for set in declared.command_sets() {
            builder
                .add_set(set)
                .unwrap_or_else(|error| panic!("the commands of the module: {error}"));
        }
    }
    let commands = Arc::new(
        builder
            .freeze()
            .unwrap_or_else(|error| panic!("the commands: {error}")),
    );
    let facts = FactSet::new();
    let given = PrepareGiven {
        facts: &facts,
        settings: &settings,
        clock,
    };
    test_support::prepare(&mut host, &scheduler, &commands, &given, &|_| true)
        .unwrap_or_else(|error| panic!("the preparation: {error}"));
    let mut world =
        test_world(types_of(&host)).unwrap_or_else(|error| panic!("the world: {error}"));
    assert_eq!(
        serve(&mut host, &mut world, &board).failed,
        0,
        "the module installs"
    );
    // No adapter at the floor: the module is blocked on the card, and only then skipped.
    if host.board().state_of("gpu")
        == Some(ModuleState::Blocked {
            capability: "gpu.adapter",
        })
    {
        eprintln!("skipped: no adapter of this machine meets the floor");
        return;
    }
    let weak = module_device(&world)
        .filter(|weak| weak.upgrade().is_some())
        .unwrap_or_else(|| panic!("the module opened its device"));
    // The stage of the editor, drawn only when asked: its image notes what it sees.
    let seen = Arc::new(Seen::default());
    let drawn = Arc::clone(&seen);
    let graph = t3dd_tasks::test_support::bound(
        &scheduler,
        GraphSpec::new(
            "readiness.image",
            vec![t3dd_tasks::test_support::exclusive_node(
                "readiness.draw",
                t3dd_base::ModuleName("test"),
                move |_, _| {
                    let texture = drawn
                        .texture
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone();
                    // A task of the image: the device through its gate alone.
                    if let Some((access, texture)) = texture
                        && let Some(device) = access.enter()
                    {
                        *drawn.state.lock().unwrap_or_else(PoisonError::into_inner) =
                            Some(device.texture_state(texture));
                    }
                    drawn.images.fetch_add(1, Ordering::AcqRel);
                    Ok(ExclusiveOutcome::Finish)
                },
            )],
        ),
    );
    let slot = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot: {error}"));
    if let Err(refused) = scheduler.install_graph(slot, graph) {
        panic!("installed: {}", refused.error);
    }
    let name = NameKey::new("readiness").unwrap_or_else(|error| panic!("a name: {error}"));
    conductor
        .add_output_stage(
            &scheduler,
            name,
            Box::new(OnDemand {
                graph: slot,
                pending: false,
            }),
        )
        .unwrap_or_else(|error| panic!("the stage: {error}"));
    let mut now = conductor.time();
    let mut cycle = |conductor: &mut FrameConductor| {
        now = now.saturating_add(PERIOD);
        conductor
            .cycle(&scheduler, &mut NoServices, now)
            .unwrap_or_else(|error| panic!("a cycle: {error}"));
    };
    // At rest: service points of the module that make nothing ready ask nothing, nothing drawn.
    for _ in 0..REST_POINTS {
        service_point(&weak, &mut host, &mut world, &board);
        for _ in 0..CYCLES_PER_REST_POINT {
            cycle(&mut conductor);
        }
    }
    assert_eq!(seen.images.load(Ordering::Acquire), 0, "at rest");
    // A texture of its own allocation, made off the image by a thread of the background.
    let maker = weak.clone();
    let texture = std::thread::spawn(move || {
        let device = maker.upgrade().unwrap_or_else(|| panic!("the device"));
        let desc = TextureDesc {
            width: SIDE,
            height: SIDE,
            mips: 1,
            layers: 1,
            samples: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsage::COPY_DESTINATION,
            kind: MemoryKind::Device,
            account: t3dd_alloc::declare_account("test.readiness")
                .unwrap_or_else(|_| panic!("an account")),
            name: t3dd_collections::intern("readiness").unwrap_or_else(|_| panic!("a name")),
        };
        device
            .create_texture(&desc, None)
            .unwrap_or_else(|error| panic!("a texture: {error:?}"))
    })
    .join()
    .unwrap_or_else(|_| panic!("the thread of the background"));
    {
        let device = weak.upgrade().unwrap_or_else(|| panic!("the device"));
        assert_eq!(
            device.texture_state(texture),
            ResourceState::AwaitingResidency
        );
    }
    let access = weak
        .upgrade()
        .unwrap_or_else(|| panic!("the device"))
        .image_access()
        .unwrap_or_else(|error| panic!("the gate of the image: {error}"));
    *seen.texture.lock().unwrap_or_else(PoisonError::into_inner) = Some((access, texture));
    // One service point of the module, then the conductor: one image, the texture in it ready.
    service_point(&weak, &mut host, &mut world, &board);
    let start = Instant::now();
    while seen.images.load(Ordering::Acquire) == 0 && start.elapsed() < WAIT_LIMIT {
        cycle(&mut conductor);
    }
    assert_eq!(seen.images.load(Ordering::Acquire), 1, "one image asked");
    assert_eq!(
        *seen.state.lock().unwrap_or_else(PoisonError::into_inner),
        Some(ResourceState::Ready),
        "the texture appears ready in it"
    );
    if let Some(device) = weak.upgrade() {
        assert!(
            device
                .destroy(t3dd_gpu::DeviceObject::Texture(texture))
                .is_ok()
        );
    }
    host.stop_all(&mut context(&mut world, &board), ChangeCause::HostStop);
}
