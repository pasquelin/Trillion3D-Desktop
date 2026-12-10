//! The tests of the module `present` served by a real host and led by a real conductor
//! (`docs/design/presentation.md` §12; amendment 23 line 12): the module `gpu` on the reference
//! backend and the module `present` in a host of the modules, whose points of service lend the
//! board of the outputs of a conductor; the reference loop of the windows on a thread of its own,
//! standing for the main thread, its state placed in the world as the module `window` places it.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use t3dd_base::{HostKind, HostSet, KnownModule, MonotonicClock, NanoDuration, Nanos, Rate};
use t3dd_command::test_support::test_registry_builder;
use t3dd_command::{Capabilities, HostFacts};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, NoServices, OutputBoard, ParkWaiter,
};
use t3dd_gpu::{
    BackendChoice, GpuBackend, GpuDevice, GpuModule, GpuSettings, QueueRole, module_device,
};
use t3dd_module::test_support::{self, PrepareGiven, host_values, present_module, types_of};
use t3dd_module::{
    ChangeCause, EngineEnd, ModuleHost, ModuleState, PresentModule, ServeLent, ServeReport,
    ServiceContext, Switch, SwitchSense,
};
use t3dd_platform::conformance::{
    NativeLog, OwnedEvent, ReferenceBackend, ask_leave, declare_window_state, one_display,
    place_window_state, test_client,
};
use t3dd_platform::{
    PumpOutlets, PumpProducers, WindowClient, WindowId, WindowMode, WindowPump, WindowSettings,
    WindowSpec,
};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};
use t3dd_topology::test_support::one_level_machine;

use crate::commands::PresentState;
use crate::counters::{LostReason, OutputCounters};
use crate::stage::OutputState;

/// The module `gpu` on the reference backend alone.
static GPU: GpuModule = GpuModule::new(&[], Some(t3dd_gpu::reference::REFERENCE_REALIZATION));
static PRESENT_GPU: PresentModule =
    present_module("gpu", &[], HostSet::of(&[HostKind::Game]), &GPU);
/// The module `gpu` on the reference backend whose adapter the listing says drives the display of
/// the tests.
static GPU_OF_THE_DISPLAY: GpuModule = GpuModule::new(
    &[],
    Some(t3dd_gpu::Realization {
        backend: BackendChoice::Reference,
        make: drives_the_display_of_the_tests,
    }),
);
static PRESENT_GPU_OF_THE_DISPLAY: PresentModule = present_module(
    "gpu",
    &[],
    HostSet::of(&[HostKind::Game]),
    &GPU_OF_THE_DISPLAY,
);

/// The reference backend, its adapter listed as driving the display of the tests.
struct DrivesTheDisplay(Box<dyn GpuBackend>);

impl GpuBackend for DrivesTheDisplay {
    fn adapters(&mut self) -> Result<Vec<t3dd_gpu::GpuAdapterInfo>, t3dd_gpu::GpuError> {
        let mut adapters = self.0.adapters()?;
        for adapter in &mut adapters {
            adapter.displays = Box::new([one_display().key]);
        }
        Ok(adapters)
    }

    fn open(
        &mut self,
        adapter: t3dd_gpu::AdapterId,
        capabilities: &t3dd_gpu::GpuCapabilities,
        options: &t3dd_gpu::DeviceOptions,
    ) -> Result<Box<dyn t3dd_gpu::DeviceBackend>, t3dd_gpu::GpuError> {
        self.0.open(adapter, capabilities, options)
    }

    fn as_any(&self) -> &dyn core::any::Any {
        self.0.as_any()
    }
}

/// Makes [`DrivesTheDisplay`].
fn drives_the_display_of_the_tests(
    options: &t3dd_gpu::BackendOptions,
) -> Result<Box<dyn GpuBackend>, t3dd_gpu::GpuError> {
    let inner = (t3dd_gpu::reference::REFERENCE_REALIZATION.make)(options)?;
    Ok(Box::new(DrivesTheDisplay(inner)))
}
static PRESENT_PRESENT: PresentModule = present_module(
    "present",
    &["gpu"],
    HostSet::of(&[HostKind::Game]),
    &crate::module::MODULE,
);
/// The directory of the tests: no module beyond those present.
static DIRECTORY: &[KnownModule] = &[];

/// Fixed (test): the bound of a wait for what must come; only a fault reaches it.
const WAIT_LIMIT: Duration = Duration::from_secs(10);
/// Fixed (test): the threads of their own the host gives its modules.
const MAX_DEDICATED_THREADS: usize = 16;
/// Fixed (test): the cores of the machine of the scheduler.
const CORES: u16 = 8;
/// Fixed (test): the waits of the conductor a window of precision reads.
const WINDOW: NonZeroUsize = NonZeroUsize::MIN;
/// Fixed (test): the cadence of the display of the tests.
const HZ: u32 = 60;
/// Fixed (test): the size of a window.
const SIZE: [u32; crate::PAIR] = [64, 48];
/// Fixed (test): the points of service a device refused for want of a watcher is not asked
/// again in.
const UNWATCHED_POINTS: u32 = 10;
/// Fixed (test): the images a test waits for.
const IMAGES: u64 = 4;
/// Fixed (test): the longest a cycle of the conductor may take while the card is held: far past
/// what a cycle without a wait takes on a loaded machine, far under the wait of a fault.
const CYCLE_BOUND: Duration = Duration::from_millis(500);
/// Fixed (test): the cycles of the conductor played while the card is held.
const HELD_CYCLES: u32 = 32;
/// Fixed (test): the native window of the first window of a test: the reference realisation
/// numbers its windows from one.
const FIRST_NATIVE: t3dd_platform::NativeWindowId = t3dd_platform::NativeWindowId(1);
/// Fixed (test): the size a window is resized to.
const RESIZED: [u32; crate::PAIR] = [96, 72];

/// What the module says of an output: its stage (number, generation), and its shared state.
type OutputSeen = (Option<(u16, u32)>, Arc<crate::stage::OutputShared>);

/// An end of the engine that does nothing.
struct NoEnd;

impl EngineEnd for NoEnd {
    fn ask_stop(&self) {}
    fn stop_and_wait(&self) {}
}

/// The host, the conductor, the world and the loop of the windows of one test.
struct Bench {
    host: ModuleHost,
    world: World,
    conductor: FrameConductor,
    board: OutputBoard,
    client: WindowClient,
    /// What the system of the reference loop says, as its events.
    events: Sender<OwnedEvent>,
    main: Option<JoinHandle<()>>,
    now: Nanos,
    /// The image every output shows, made once.
    shown: Option<t3dd_gpu::TextureId>,
    // Last: the threads attached and the graphs go before it.
    scheduler: Scheduler,
}

impl Bench {
    /// The bench, `present` on at the start when `present_on`.
    fn new(present_on: bool) -> Self {
        Self::on(present_on, &PRESENT_GPU)
    }

    /// The bench on the module `gpu` of `gpu`, `present` on at the start when `present_on`.
    fn on(present_on: bool, gpu: &'static PresentModule) -> Self {
        let scheduler = Scheduler::start(
            &t3dd_tasks::test_support::test_config(),
            &one_level_machine(CORES),
        )
        .unwrap_or_else(|error| panic!("the scheduler: {error}"));
        let attached = scheduler
            .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("the conductor attached: {error}"));
        let waiter = Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), WINDOW));
        let conductor = FrameConductor::new(
            &FrameSettings::default(),
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )
        .unwrap_or_else(|error| panic!("the conductor: {error}"));
        let board = conductor.output_board();
        let (main, client, events) = loop_on_its_thread();
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            &[gpu, &PRESENT_PRESENT],
            DIRECTORY,
            host_values(MAX_DEDICATED_THREADS),
            clock,
        )
        .unwrap_or_else(|error| panic!("the host: {error}"));
        let mut builder = test_registry_builder(
            DIRECTORY,
            HostFacts {
                capabilities: Capabilities::GPU,
                ..HostFacts::for_tests()
            },
        );
        for (_, declared) in host.declarations() {
            for set in declared.command_sets() {
                builder
                    .add_set(set)
                    .unwrap_or_else(|error| panic!("the commands: {error}"));
            }
        }
        let commands = Arc::new(
            builder
                .freeze()
                .unwrap_or_else(|error| panic!("the commands: {error}")),
        );
        let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(GpuSettings {
            backend: BackendChoice::Reference,
            ..GpuSettings::default()
        })];
        let facts = FactSet::new();
        let given = PrepareGiven {
            facts: &facts,
            settings: &settings,
            clock,
        };
        test_support::prepare(&mut host, &scheduler, &commands, &given, &|name| {
            present_on || name.0 != "present"
        })
        .unwrap_or_else(|error| panic!("the preparation: {error}"));
        let mut types = types_of(&host);
        declare_window_state(&mut types);
        let mut world = test_world(types).unwrap_or_else(|error| panic!("the world: {error}"));
        place_window_state(&mut world, &client).unwrap_or_else(|error| panic!("{error}"));
        let now = conductor.time();
        let mut bench = Self {
            host,
            world,
            conductor,
            board,
            client,
            events,
            main: Some(main),
            now,
            shown: None,
            scheduler,
        };
        assert_eq!(bench.serve().failed, 0, "the modules install");
        bench
    }

    /// One point of service of the host, lending the board.
    fn serve(&mut self) -> ServeReport {
        let wanted = self.host.board().wanted_generation();
        self.host.graphs_in_force(wanted);
        self.host.serve(
            &mut ServiceContext {
                track: t3dd_base::TrackId::from_raw(0),
                world: &mut self.world,
                output: Some(&self.board),
            },
            ServeLent {
                settings: None,
                budget: None,
            },
        )
    }

    /// One cycle of the conductor, one period later.
    fn cycle(&mut self) {
        self.now = self.now.saturating_add(period());
        self.conductor
            .cycle(&self.scheduler, &mut NoServices, self.now)
            .unwrap_or_else(|error| panic!("a cycle: {error}"));
    }

    /// Serves and cycles until `done`, at most `WAIT_LIMIT`.
    fn until(&mut self, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < WAIT_LIMIT {
            if done(self) {
                return true;
            }
            self.serve();
            self.show_everywhere();
            self.ask_images();
            self.cycle();
            self.client.wake_loop();
            thread::sleep(Duration::from_millis(1));
        }
        done(self)
    }

    /// Gives every output an image to show, made once on the device of the module.
    fn show_everywhere(&mut self) {
        let Ok(state) = self.world.resource::<PresentState>() else {
            return;
        };
        let records: Vec<_> = state
            .shared
            .outputs()
            .iter()
            .map(|record| Arc::clone(&record.shared))
            .collect();
        if records.iter().all(|shared| shared.shows_something()) {
            return;
        }
        let shown = match self.shown {
            Some(shown) => shown,
            None => {
                let Some(device) = module_device(&self.world).and_then(|weak| weak.upgrade())
                else {
                    return;
                };
                let made = device
                    .create_texture(
                        &t3dd_gpu::TextureDesc {
                            width: SIZE[0],
                            height: SIZE[1],
                            mips: 1,
                            layers: 1,
                            samples: 1,
                            format: crate::thread::SDR_FORMAT,
                            usage: t3dd_gpu::TextureUsage::COPY_SOURCE,
                            kind: t3dd_gpu::MemoryKind::Device,
                            account: t3dd_alloc::declare_account("present.test")
                                .unwrap_or_else(|error| panic!("{error}")),
                            name: t3dd_collections::intern("present.test")
                                .unwrap_or_else(|error| panic!("{error}")),
                        },
                        None,
                    )
                    .unwrap_or_else(|error| panic!("the image shown: {error}"));
                self.shown = Some(made);
                made
            }
        };
        for shared in records {
            if !shared.shows_something() {
                shared.show(Some((shown, SIZE)));
            }
        }
    }

    /// Asks an image of every stage added, as the system asks one: no track publishes news here.
    fn ask_images(&self) {
        let Ok(state) = self.world.resource::<PresentState>() else {
            return;
        };
        let requests = self.board.image_requests();
        for record in state.shared.outputs().iter() {
            if let Some((stage, _)) = record.stage {
                requests.request(t3dd_frame::conductor::OutputId::from_raw(stage));
            }
        }
    }

    /// A window, open.
    fn window(&mut self) -> WindowId {
        let id = self
            .client
            .request_create(&WindowSpec {
                title: "present".into(),
                size_px: Some(SIZE),
                mode: WindowMode::Windowed,
                decorations: true,
                ime: false,
            })
            .unwrap_or_else(|error| panic!("a window: {error}"));
        let client = self.client.clone();
        assert!(
            self.until(|_| client.window(id).is_ok_and(|view| view.created)),
            "the window opens"
        );
        id
    }

    /// What the module says of its output of `window`: its stage, and its counts.
    fn output_of(&self, window: WindowId) -> Option<OutputSeen> {
        let state = self.world.resource::<PresentState>().ok()?;
        let outputs = state.shared.outputs();
        outputs
            .iter()
            .find(|record| record.window == window)
            .map(|record| (record.stage, Arc::clone(&record.shared)))
    }

    /// Waits until the output of `window` presented `images` images.
    fn presented(&mut self, window: WindowId, images: u64) -> bool {
        self.until(|bench| {
            bench.output_of(window).is_some_and(|(_, shared)| {
                OutputCounters::read(&shared.counters.presented) >= images
            })
        })
    }

    /// Holds the main queue of the reference device of the module `gpu` (`held`), or lets it
    /// go and brings the card to every value submitted: held, a submission executes but the card
    /// never reaches its value.
    fn hold_the_card(&self, held: bool) {
        let device = self
            .device()
            .upgrade()
            .unwrap_or_else(|| panic!("the device"));
        let main = device.queues().native(QueueRole::Main);
        let reference = device
            .realization()
            .downcast_ref::<t3dd_gpu::reference::ReferenceDevice>()
            .unwrap_or_else(|| panic!("the reference device"));
        reference.hold_queue(main, held);
        if !held {
            reference.simulate_progress(main, u64::MAX);
        }
    }

    /// What `present.status` says of the output of `window`.
    fn status_of(&self, window: WindowId) -> Option<crate::commands::OutputStatus> {
        let state = self.world.resource::<PresentState>().ok()?;
        state
            .status(None)
            .ok()?
            .outputs
            .into_iter()
            .find(|output| WindowId::parse(&output.window).is_ok_and(|id| id == window))
    }

    /// The device of the module `gpu`.
    fn device(&self) -> Weak<GpuDevice> {
        module_device(&self.world).unwrap_or_else(|| panic!("the module gpu opened its device"))
    }

    /// Switches `present` by `sense`, then serves until it took effect.
    fn switch_present(&mut self, sense: SwitchSense, state: ModuleState) {
        let _ = self
            .host
            .board()
            .request(
                "present",
                Switch {
                    sense,
                    admin: true,
                    invocation: 0,
                },
            )
            .unwrap_or_else(|error| panic!("the switch: {error}"));
        assert!(
            self.until(|bench| bench.host.board().state_of("present") == Some(state)),
            "present switched"
        );
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if thread::panicking() {
            return;
        }
        self.host.stop_all(
            &mut ServiceContext {
                track: t3dd_base::TrackId::from_raw(0),
                world: &mut self.world,
                output: Some(&self.board),
            },
            ChangeCause::HostStop,
        );
        // The surfaces given up go on the main thread before the windows.
        ask_leave(&self.client);
        if let Some(main) = self.main.take() {
            let _ = main.join();
        }
    }
}

/// The period of the display of the tests.
fn period() -> NanoDuration {
    NanoDuration(u64::try_from(Rate::whole(HZ).instant_ns(1)).unwrap_or(u64::MAX))
}

/// The reference loop of the windows on a thread of its own, on a display at `HZ`; the sender of
/// the events of its system.
fn loop_on_its_thread() -> (JoinHandle<()>, WindowClient, Sender<OwnedEvent>) {
    let sized = |count: usize| NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN);
    let client = test_client(sized(4), sized(16), sized(2), sized(64));
    let loop_client = client.clone();
    let (ready, started) = channel();
    let main = thread::spawn(move || {
        let display = t3dd_platform::DisplayInfo {
            nominal: Some(Rate::whole(HZ)),
            ..one_display()
        };
        let (backend, events, _passages) =
            ReferenceBackend::new(NativeLog::default(), vec![display]);
        let _ = ready.send(events);
        let settings = WindowSettings {
            pump_class: t3dd_tasks::DedicatedClass::Critical,
            max: sized(4),
            request_capacity: sized(16),
            display_max: sized(2),
            title_max_bytes: sized(64),
            read_retries: 4,
            close_policy: t3dd_platform::settings::ClosePolicy::Notify,
            initial_size_permille: 500,
            pixels_per_line: 16.0,
            notice_capacity: 16,
            surface_release_warn_ms: 250,
            display_poll_ms: 2_000,
        };
        let pump = WindowPump::new(
            None,
            Box::new(backend),
            PumpProducers::none(),
            &loop_client,
            PumpOutlets::default(),
            &settings,
            MonotonicClock::start(),
        )
        .unwrap_or_else(|error| panic!("the loop: {error}"));
        let _ = pump.run(&NoEnd);
    });
    let events = started
        .recv_timeout(WAIT_LIMIT)
        .unwrap_or_else(|error| panic!("the loop starts: {error}"));
    (main, client, events)
}

/// The stage of a window is added through the board of the outputs: its identifier is read at
/// the lease, and its images are presented. Fault seen failing: the lease let go as soon as it
/// is read `Added` (the stage leaves, no image comes).
#[test]
fn present_adds_its_stage_through_the_board() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(
        bench.until(|bench| bench
            .output_of(window)
            .is_some_and(|(stage, _)| stage.is_some())),
        "the stage added: {:?} {:?} {:?}",
        bench.host.board().state_of("present"),
        bench
            .world
            .resource::<PresentState>()
            .ok()
            .map(|state| state.status(None)),
        bench.host.board().state_of("gpu")
    );
    let presented = bench.presented(window, IMAGES);
    assert!(
        presented,
        "its images presented: {:?}",
        bench
            .world
            .resource::<PresentState>()
            .ok()
            .map(|state| state.status(None))
    );
}

/// Between two points of service, `present` holds no device: the strong references to the device
/// are those of the module `gpu` alone. Fault seen failing: the device kept in the state of the
/// module.
#[test]
fn present_holds_no_device_between_service_points() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let device = bench.device();
    bench.serve();
    let with_present = device.strong_count();
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    let without_present = device.strong_count();
    assert_eq!(with_present, without_present, "present holds no device");
}

/// Two windows of one device: their images never overlap (one group), none is refused, both
/// present. Fault seen failing: `image_group` at `None` (the second lend refused and counted).
#[test]
fn two_windows_of_one_device_never_overlap_their_images() {
    let mut bench = Bench::new(true);
    let first = bench.window();
    let second = bench.window();
    let watch = Arc::new(crate::stage::ImagesOut::default());
    assert!(
        bench.until(|bench| [first, second].iter().all(|window| {
            bench.output_of(*window).is_some_and(|(_, shared)| {
                Arc::ptr_eq(shared.watch.get_or_init(|| Arc::clone(&watch)), &watch)
            })
        })),
        "both outputs watched"
    );
    assert!(bench.presented(first, IMAGES), "the first presents");
    assert!(bench.presented(second, IMAGES), "the second presents");
    for window in [first, second] {
        let Some((_, shared)) = bench.output_of(window) else {
            panic!("an output");
        };
        assert_eq!(
            shared.counters.lost(LostReason::ImageOverlap),
            0,
            "no lend refused"
        );
    }
    assert_eq!(
        watch.most.load(core::sync::atomic::Ordering::Acquire),
        1,
        "never two images of the device out"
    );
}

/// A lend refused (a list of the device lent already) is an image lost, counted, never a crash;
/// the output goes on once the list is taken back. Fault seen failing: `LendRefused` not counted
/// (`image_done` maps it to no loss).
#[test]
fn a_refused_lend_is_a_lost_image_never_a_crash() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let device = bench
        .device()
        .upgrade()
        .unwrap_or_else(|| panic!("the device"));
    let foreign = device.new_image_tapes();
    assert!(
        device.lend_image_tapes(foreign).is_ok(),
        "a list lent by another"
    );
    drop(device);
    assert!(
        bench.until(|bench| bench
            .output_of(window)
            .is_some_and(|(_, shared)| { shared.counters.lost(LostReason::ImageOverlap) > 0 })),
        "the image lost, counted"
    );
    let device = bench
        .device()
        .upgrade()
        .unwrap_or_else(|| panic!("the device"));
    drop(device.take_back_image_tapes());
    drop(device);
    let before = bench.output_of(window).map_or(0, |(_, shared)| {
        OutputCounters::read(&shared.counters.presented)
    });
    assert!(bench.presented(window, before + 1), "the output goes on");
}

/// A list of the tapes lost after a fault of a node: the image lost `ImageAborted`, counted once
/// in `tapes_lost`, the output rebuilt at the next point of service, and the images after it
/// presented. Fault seen failing: `NoList` taken as `ImageOverlap`, the output never rebuilt
/// (every image after it lost).
#[test]
fn a_lost_list_rebuilds_the_output_once() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let Some((_, shared)) = bench.output_of(window) else {
        panic!("an output");
    };
    // Taken between two images: the case may be borrowed by one in flight, tried again.
    assert!(
        bench.until(|_| shared.lose_list_for_tests()),
        "the list taken out of its case"
    );
    assert!(
        bench.until(|_| OutputCounters::read(&shared.counters.tapes_lost) == 1),
        "the list lost, counted"
    );
    assert!(
        shared.counters.lost(LostReason::ImageAborted) >= 1,
        "the image lost, said"
    );
    let before = OutputCounters::read(&shared.counters.presented);
    let again = bench.presented(window, before + IMAGES);
    assert!(
        again,
        "the output rebuilt presents again: {:?}",
        bench
            .world
            .resource::<PresentState>()
            .ok()
            .map(|state| state.status(None))
    );
    assert_eq!(
        OutputCounters::read(&shared.counters.tapes_lost),
        1,
        "lost once"
    );
}

/// `present.output.reread` reads the capabilities of the surface again, on its thread of
/// presentation: the formats and the modes it announces, said by `present.status`. Fault seen
/// failing: the ask never read by the thread (no read made).
#[test]
fn an_output_read_again_reads_the_capabilities_of_its_surface() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    {
        let state = bench
            .world
            .resource::<PresentState>()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(state.reread(window).is_ok_and(|asked| asked.asked));
    }
    let Some((_, shared)) = bench.output_of(window) else {
        panic!("an output");
    };
    assert!(
        bench.until(|_| shared.capabilities().1 >= 1),
        "the capabilities read"
    );
    let ([formats, modes], _) = shared.capabilities();
    assert!(formats > 0 && modes > 0, "what the surface announces");
}

/// A device without a watcher: no output is posed, `present.status` says it, and the gate is
/// never asked again of that device, however many points of service come. Fault seen failing:
/// the gate asked again at each point of service (the count of the gates asked climbs).
#[test]
fn an_unwatched_device_stops_the_outputs_without_a_loop() {
    let mut bench = Bench::new(true);
    let device = bench
        .device()
        .upgrade()
        .unwrap_or_else(|| panic!("the device"));
    device.withhold_watch_for_tests(true);
    drop(device);
    let window = bench.window();
    let shared = Arc::clone(
        &bench
            .world
            .resource::<PresentState>()
            .unwrap_or_else(|error| panic!("{error}"))
            .shared,
    );
    assert!(
        bench.until(|_| shared
            .device_unwatched
            .load(core::sync::atomic::Ordering::Relaxed)),
        "the device said unwatched"
    );
    let asked = shared
        .gates_asked
        .load(core::sync::atomic::Ordering::Relaxed);
    for _ in 0..UNWATCHED_POINTS {
        shared.ask_service_for_tests();
        bench.serve();
        bench.cycle();
    }
    assert_eq!(
        shared
            .gates_asked
            .load(core::sync::atomic::Ordering::Relaxed),
        asked,
        "no gate asked again of the device refused"
    );
    assert!(
        bench
            .output_of(window)
            .is_some_and(|(stage, _)| stage.is_none()),
        "no stage posed"
    );
    if let Some(device) = bench.device().upgrade() {
        device.withhold_watch_for_tests(false);
    }
}

/// `present` switched off costs nothing: no output, no thread of presentation, no surface; the
/// window stays. Fault seen failing: the outputs kept by the stop of the module.
#[test]
fn present_off_costs_nothing() {
    let mut bench = Bench::new(false);
    let window = bench.window();
    for _ in 0..IMAGES {
        bench.serve();
        bench.cycle();
    }
    assert!(
        bench.world.resource::<PresentState>().is_err(),
        "no state of the module"
    );
    let view = bench
        .client
        .window(window)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(view.holders, 1, "no surface holds the window");
}

/// `present` stopped and started again keeps its windows: the old surface goes, a new one is made
/// on the same window, its identifier unchanged, and images come again. Fault seen failing: the
/// stop of the module that asks the windows closed.
#[test]
fn present_reload_recreates_surfaces_in_kept_windows() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    let client = bench.client.clone();
    assert!(
        bench.until(|_| client.window(window).is_ok_and(|view| view.holders == 1)),
        "the surface went, the window kept"
    );
    bench.switch_present(SwitchSense::On, ModuleState::On);
    assert!(
        bench.presented(window, 1),
        "a new surface presents on the same window"
    );
    let Some((_, shared)) = bench.output_of(window) else {
        panic!("an output");
    };
    assert_eq!(shared.state(), OutputState::Running);
}

/// `no_wait_on_frame_threads_for_present` (`docs/design/presentation.md` §3.12, D3): the card
/// held, no image reaching it, the bound of the images in flight is kept by the counts alone:
/// every cycle of the conductor returns within `CYCLE_BOUND`, the images launched stop at the
/// bound, and once the card goes on the output presents again. Fault seen failing: the stage that
/// waits, on the thread of the conductor, for an image in flight to reach the card before it asks
/// the next one (a cycle takes the whole wait).
#[test]
fn no_wait_on_frame_threads_for_present() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    bench.hold_the_card(true);
    let Some((_, shared)) = bench.output_of(window) else {
        panic!("an output");
    };
    let mut slowest = Duration::ZERO;
    for _ in 0..HELD_CYCLES {
        bench.serve();
        bench.ask_images();
        let began = Instant::now();
        bench.cycle();
        slowest = slowest.max(began.elapsed());
        thread::sleep(Duration::from_millis(1));
    }
    assert!(
        slowest < CYCLE_BOUND,
        "a cycle waited {slowest:?} while the card was held"
    );
    let rendered = OutputCounters::read(&shared.counters.rendered);
    for _ in 0..HELD_CYCLES {
        bench.serve();
        bench.ask_images();
        bench.cycle();
    }
    assert_eq!(
        OutputCounters::read(&shared.counters.rendered),
        rendered,
        "no image launched past the bound of the images in flight"
    );
    bench.hold_the_card(false);
    let presented = OutputCounters::read(&shared.counters.presented);
    assert!(
        bench.presented(window, presented + 1),
        "the output presents again once the card goes on"
    );
}

/// `resize_never_waits_for_gpu_idle` (`docs/design/presentation.md` §2, LAT-F12; `gpu.md`
/// §3.20): the card held, an image in flight never reaching it, a window resized has its surface
/// made again at the new size and its output with it, the card still held: the chain before
/// retires, nothing waits for the card to empty. Fault seen failing: the thread of presentation
/// waiting for the card to reach its last presentation before it makes the chain again (the
/// size never comes while the card is held).
#[test]
fn resize_never_waits_for_gpu_idle() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    bench.hold_the_card(true);
    let Some((_, shared)) = bench.output_of(window) else {
        panic!("an output");
    };
    // One image presented that the card never reaches: in flight when the window is resized.
    let before = OutputCounters::read(&shared.counters.presented);
    assert!(
        bench.presented(window, before + 1),
        "an image in flight on the card held"
    );
    let device = bench.device();
    let completed = device
        .upgrade()
        .map(|device| device.completed(QueueRole::Main));
    // The size asked, then the size the system says.
    bench
        .client
        .request_changes(window, &[t3dd_platform::WindowChange::Size(RESIZED)])
        .unwrap_or_else(|error| panic!("the resize: {error}"));
    bench
        .events
        .send(OwnedEvent::Resized {
            window: FIRST_NATIVE,
            size_px: RESIZED,
        })
        .unwrap_or_else(|error| panic!("the size said: {error}"));
    bench.client.wake_loop();
    assert!(
        bench.until(|_| shared.output().is_some_and(|(_, size)| size == RESIZED)
            && shared.state() == OutputState::Running),
        "the surface and its output made again at the new size: {:?} {:?}",
        shared.output(),
        bench.status_of(window)
    );
    assert_eq!(
        device
            .upgrade()
            .map(|device| device.completed(QueueRole::Main)),
        completed,
        "the card held all along"
    );
    bench.hold_the_card(false);
    let presented = OutputCounters::read(&shared.counters.presented);
    assert!(
        bench.presented(window, presented + 1),
        "the output presents at its new size"
    );
}

/// `the_card_of_the_display_is_read_with_the_surface` (`docs/design/presentation.md` §3.8,
/// amendment 24; `gpu.md` amendment 50): as the surface of a window is made, the card of the
/// display the system gives the window is read by the identifier of that display: a card whose
/// listing says it drives the display of the tests says `this_device`; one that cannot say,
/// `not_said`. Faults seen failing: the card never read (`unread`); the display of the mode of
/// the window read instead of the one the system gives it (`no_display`).
#[test]
fn the_card_of_the_display_is_read_with_the_surface() {
    for (gpu, said) in [
        (&PRESENT_GPU_OF_THE_DISPLAY, "this_device"),
        (&PRESENT_GPU, "not_said"),
    ] {
        let mut bench = Bench::on(true, gpu);
        let window = bench.window();
        assert!(bench.presented(window, 1), "an image presented");
        assert_eq!(
            bench.status_of(window).map(|status| status.display_card),
            Some(said.to_owned())
        );
    }
}
