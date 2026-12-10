//! The tests of the module `present` served by a real host and led by a real conductor
//! (`docs/design/presentation.md` §12; amendment 23 line 12): the module `gpu` on the reference
//! backend and the module `present` in a host of the modules, whose points of service lend the
//! board of the outputs of a conductor; the reference loop of the windows on a thread of its own,
//! standing for the main thread, its state placed in the world as the module `window` places it.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use t3dd_base::test_support::until_within;
use t3dd_base::{HostKind, HostSet, KnownModule, MonotonicClock, NanoDuration, Nanos, Rate};
use t3dd_command::test_support::test_registry_builder;
use t3dd_command::{Capabilities, HostFacts};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameConductor, FrameSettings, NoServices, OutputBoard,
    ParkWaiter,
};
use t3dd_frame::settings::OutputBoardSettings;
use t3dd_gpu::{
    BackendChoice, GpuBackend, GpuDevice, GpuModule, GpuSettings, QueueRole, module_device,
};
use t3dd_module::test_support::{self, PrepareGiven, host_values, present_module, types_of};
use t3dd_module::{
    ChangeCause, ModuleHost, ModuleState, PresentModule, ServeLent, ServeReport, ServiceContext,
    Switch, SwitchSense,
};
use t3dd_platform::conformance::{
    NativeLog, OwnedEvent, ask_leave, declare_window_state, one_display, place_window_state,
};
use t3dd_platform::{NativeWindowId, WindowClient, WindowId};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};
use t3dd_topology::test_support::one_level_machine;

use crate::commands::PresentState;
use crate::counters::{LostReason, OutputCounters};
use crate::stage::{OutputShared, OutputState};
use crate::tests::{
    HZ, LOOK, PATIENCE, SIZE, period, reference_loop, test_texture_desc, window_spec,
};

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

/// Fixed (test): the threads of their own the host gives its modules.
const MAX_DEDICATED_THREADS: usize = 16;
/// Fixed (test): the cores of the machine of the scheduler.
const CORES: u16 = 8;
/// Fixed (test): the waits of the conductor a window of precision reads.
const WINDOW: NonZeroUsize = NonZeroUsize::MIN;
/// Fixed (test): the points of service a device refused for want of a watcher is not asked
/// again in.
const UNWATCHED_POINTS: u32 = 10;
/// Fixed (test): the images a test waits for.
const IMAGES: u64 = 4;
/// Fixed (test): the cycles of the conductor played while the card is held.
const HELD_CYCLES: u32 = 32;
/// Fixed (test): the cycles in a row without a new image that say the bound reached.
const STILL_CYCLES: u32 = 8;
/// Fixed (test): the resizes timed, the card free then held: the quickest of each compared.
const RESIZES: u32 = 4;
/// Fixed (test): the size a window is resized to.
const RESIZED: [u32; crate::PAIR] = [96, 72];
/// Fixed (test): the size a window is resized to while the card is held.
const RESIZED_HELD: [u32; crate::PAIR] = [80, 60];

/// Fixed (test): the number of the source that listens to the events of the module.
const LISTENER: u32 = 7;
/// Fixed (test): the events a read takes at most.
const EVENTS_READ: usize = 64;
/// Fixed (test): the words of an event.
const EVENT_WORDS: usize = t3dd_command::EVENT_PAYLOAD_WORDS;

/// A subscription of a test to the events of the module.
struct Listener {
    source: t3dd_command::SourceId,
    id: t3dd_command::SubscriptionId,
}

/// What the module says of an output: its stage (number, generation), and its shared state.
type OutputSeen = (Option<(u16, u32)>, Arc<OutputShared>);

/// The host, the conductor, the world and the loop of the windows of one test.
struct Bench {
    host: ModuleHost,
    world: World,
    conductor: FrameConductor,
    board: OutputBoard,
    client: WindowClient,
    /// What the system of the reference loop says, as its events.
    events: Sender<OwnedEvent>,
    /// What the reference loop does natively.
    log: NativeLog,
    main: Option<JoinHandle<()>>,
    now: Nanos,
    /// The period of the display of the tests.
    period: NanoDuration,
    /// The image every output shows, made once.
    shown: Option<t3dd_gpu::TextureId>,
    /// The registry of the commands, whose events a test listens to.
    commands: Arc<t3dd_command::Registry>,
    /// What sorts the events emitted, taken once.
    sorter: t3dd_command::EventSorter,
    /// The service lot that applies the calls of the commands to the world, as node S2 does.
    lot: t3dd_command::test_support::TestServiceLot,
    /// The calls of global commands the lot applied.
    commands_applied: u32,
    // Last: the threads attached and the graphs go before it.
    scheduler: Scheduler,
}

/// What a bench is made with.
struct Setup {
    /// Whether `present` is on at the start.
    present_on: bool,
    /// The module `gpu`.
    gpu: &'static PresentModule,
    /// The cadence the display of the tests says; `None`, it says none.
    cadence: Option<Rate>,
    /// The requests of a stage the board of the outputs holds in flight
    /// (`frame.output.stage_requests_max`).
    stage_requests_max: u32,
    /// `gpu.images_in_flight_capacity` of the device; `None`, its default.
    in_flight_capacity: Option<u32>,
}

impl Setup {
    /// The bench of most tests: the reference, a display at `HZ`, the board of the defaults.
    fn new(present_on: bool) -> Self {
        Self {
            present_on,
            gpu: &PRESENT_GPU,
            cadence: Some(Rate::whole(HZ)),
            stage_requests_max: OutputBoardSettings::default().stage_requests_max,
            in_flight_capacity: None,
        }
    }
}

impl Bench {
    /// The bench, `present` on at the start when `present_on`.
    fn new(present_on: bool) -> Self {
        Self::of(&Setup::new(present_on))
    }

    /// The bench of `setup`.
    fn of(setup: &Setup) -> Self {
        let scheduler = Scheduler::start(
            &t3dd_tasks::test_support::test_config(),
            &one_level_machine(CORES),
        )
        .unwrap_or_else(|error| panic!("the scheduler: {error}"));
        let attached = scheduler
            .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("the conductor attached: {error}"));
        let waiter = Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), WINDOW));
        let board = OutputBoard::new(
            waiter.wake_handle(),
            scheduler.clock(),
            0,
            &OutputBoardSettings {
                stage_requests_max: setup.stage_requests_max,
                ..OutputBoardSettings::default()
            },
        );
        let conductor = FrameConductor::with_output_board(
            &FrameSettings::default(),
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
            board,
        )
        .unwrap_or_else(|error| panic!("the conductor: {error}"));
        let board = conductor.output_board();
        let log = NativeLog::default();
        let display = t3dd_platform::DisplayInfo {
            nominal: setup.cadence,
            ..one_display()
        };
        let started = reference_loop(log.clone(), display);
        let client = started.client;
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            &[setup.gpu, &PRESENT_PRESENT],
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
        let mut settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(GpuSettings {
            backend: BackendChoice::Reference,
            ..GpuSettings::default()
        })];
        if let Some(capacity) = setup.in_flight_capacity {
            settings.push(Box::new(t3dd_gpu::GpuFlightSettings {
                images_in_flight_capacity: capacity,
            }));
        }
        let facts = FactSet::new();
        let given = PrepareGiven {
            facts: &facts,
            settings: &settings,
            clock,
        };
        test_support::prepare(&mut host, &scheduler, &commands, &given, &|name| {
            setup.present_on || name.0 != "present"
        })
        .unwrap_or_else(|error| panic!("the preparation: {error}"));
        let mut types = types_of(&host);
        declare_window_state(&mut types);
        let mut world = test_world(types).unwrap_or_else(|error| panic!("the world: {error}"));
        place_window_state(&mut world, &client).unwrap_or_else(|error| panic!("{error}"));
        let now = conductor.time();
        let sorter = commands
            .event_sorter()
            .unwrap_or_else(|| panic!("the sorter of the events"));
        let lot = t3dd_command::test_support::TestServiceLot::open(&commands)
            .unwrap_or_else(|error| panic!("the service lot: {error}"));
        let mut bench = Self {
            host,
            world,
            conductor,
            board,
            client,
            events: started.events,
            log,
            main: Some(started.main),
            now,
            period: period(),
            shown: None,
            commands,
            sorter,
            lot,
            commands_applied: 0,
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
        self.now = self.now.saturating_add(self.period);
        self.conductor
            .cycle(&self.scheduler, &mut NoServices, self.now)
            .unwrap_or_else(|error| panic!("a cycle: {error}"));
    }

    /// Serves and cycles until `done`, at most `PATIENCE`.
    fn until(&mut self, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        until_within(PATIENCE, LOOK, &mut || {
            if done(self) {
                return true;
            }
            self.serve();
            self.apply_commands();
            self.show_everywhere();
            self.ask_images();
            self.cycle();
            self.client.wake_loop();
            false
        })
    }

    /// Applies the calls of the commands waiting, as node S2 does at its lot.
    fn apply_commands(&mut self) {
        let (_, global) = self.lot.run(&self.commands, &mut self.world);
        self.commands_applied += global;
    }

    /// Gives every output an image to show, made once on the device of the module.
    fn show_everywhere(&mut self) {
        let Ok(state) = self.world.resource::<PresentState>() else {
            return;
        };
        if state
            .shared
            .outputs()
            .iter()
            .all(|record| record.shared.shows_something())
        {
            return;
        }
        let records: Vec<_> = state
            .shared
            .outputs()
            .iter()
            .map(|record| Arc::clone(&record.shared))
            .collect();
        let shown = match self.shown {
            Some(shown) => shown,
            None => {
                let Some(device) = module_device(&self.world).and_then(|weak| weak.upgrade())
                else {
                    return;
                };
                let made = device
                    .create_texture(&test_texture_desc(SIZE), None)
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
            .request_create(&window_spec())
            .unwrap_or_else(|error| panic!("a window: {error}"));
        assert!(
            self.until(|bench| bench.client.window(id).is_ok_and(|view| view.created)),
            "the window opens"
        );
        id
    }

    /// The native window the reference loop made last.
    fn last_native(&self) -> NativeWindowId {
        crate::tests::last_native(&self.log)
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

    /// The shared state of the output of `window`.
    fn shared_of(&self, window: WindowId) -> Arc<OutputShared> {
        self.output_of(window)
            .map(|(_, shared)| shared)
            .unwrap_or_else(|| panic!("an output"))
    }

    /// What `present.status` says, for a failure.
    fn status(&self) -> String {
        format!(
            "{:?}",
            self.world
                .resource::<PresentState>()
                .ok()
                .map(|state| state.status(None))
        )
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
        let device = self.strong_device();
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

    /// Makes the surfaces of the reference device of the module `gpu` announce a chain without
    /// 8-bit BGRA (`on`), from their next making or read of their capabilities, or every format
    /// again: a system that changes what a surface carries.
    fn announce_rgba_only(&self, on: bool) {
        self.strong_device()
            .realization()
            .downcast_ref::<t3dd_gpu::reference::ReferenceDevice>()
            .unwrap_or_else(|| panic!("the reference device"))
            .announce_rgba_only(on);
    }

    /// Asks `present.output.reread` of the output of `window`, as the command does: whether it
    /// was asked.
    fn ask_reread(&self, window: WindowId) -> bool {
        self.world
            .resource::<PresentState>()
            .ok()
            .and_then(|state| state.reread(window).ok())
            .is_some_and(|asked| asked.asked)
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

    /// Listens to the events `topics` of the module, from now on.
    fn listen(&self, topics: &[&str]) -> Listener {
        let topics: Vec<t3dd_command::TopicId> = topics
            .iter()
            .map(|name| {
                self.commands
                    .topic(name)
                    .unwrap_or_else(|| panic!("the topic {name}"))
            })
            .collect();
        let source = t3dd_command::SourceId::live(LISTENER);
        let id = self
            .commands
            .subscribe(source, &topics)
            .unwrap_or_else(|| panic!("a subscription"));
        Listener { source, id }
    }

    /// The events `listener` heard since its last read: the name of each topic and its words.
    fn heard(&mut self, listener: &Listener) -> Vec<(&'static str, [u64; EVENT_WORDS])> {
        self.commands.sort_events(&mut self.sorter);
        let read = self
            .commands
            .read_subscription(listener.source, listener.id, EVENTS_READ)
            .unwrap_or_else(|error| panic!("the events: {error}"));
        read.events
            .iter()
            .map(|event| {
                let name = self
                    .commands
                    .topic_decls()
                    .nth(usize::from(event.topic))
                    .map_or("", |(decl, _)| decl.name);
                (name, event.payload)
            })
            .collect()
    }

    /// The device of the module `gpu`.
    fn device(&self) -> Weak<GpuDevice> {
        module_device(&self.world).unwrap_or_else(|| panic!("the module gpu opened its device"))
    }

    /// The device of the module `gpu`, held.
    fn strong_device(&self) -> Arc<GpuDevice> {
        self.device()
            .upgrade()
            .unwrap_or_else(|| panic!("the device"))
    }

    /// The strong references to `device` once they hold still: two reads a look apart that agree,
    /// so that a gate entered for a moment by a thread or a node is never counted.
    fn settled_strong_count(device: &Weak<GpuDevice>) -> usize {
        let mut count = device.strong_count();
        let settled = until_within(PATIENCE, LOOK, &mut || {
            let before = count;
            thread::sleep(LOOK);
            count = device.strong_count();
            before == count
        });
        assert!(settled, "the references to the device hold still");
        count
    }

    /// Resizes `window` to `size`, then to its first size, `RESIZES` times, the size asked then
    /// said by the system: the time of each until its output `shared` runs at the size asked.
    fn resizes(
        &mut self,
        window: WindowId,
        shared: &OutputShared,
        size: [u32; crate::PAIR],
    ) -> Vec<Duration> {
        let mut took = Vec::new();
        for _ in 0..RESIZES {
            for to in [size, SIZE] {
                took.push(self.timed_resize(window, shared, to));
            }
        }
        took
    }

    /// Resizes `window` to `to`, the size asked then said by the system: the time until its
    /// output `shared` runs at it.
    fn timed_resize(
        &mut self,
        window: WindowId,
        shared: &OutputShared,
        to: [u32; crate::PAIR],
    ) -> Duration {
        let began = Instant::now();
        self.resize(window, to);
        assert!(
            self.until(|_| shared.output().is_some_and(|(_, made)| made == to)
                && shared.state() == OutputState::Running),
            "the surface and its output made again at {to:?}: {:?} {:?}",
            shared.output(),
            self.status_of(window)
        );
        began.elapsed()
    }

    /// Asks `window` the size `size`, then says it as the system does.
    fn resize(&self, window: WindowId, size: [u32; crate::PAIR]) {
        self.client
            .request_changes(window, &[t3dd_platform::WindowChange::Size(size)])
            .unwrap_or_else(|error| panic!("the resize: {error}"));
        self.events
            .send(OwnedEvent::Resized {
                window: self.last_native(),
                size_px: size,
            })
            .unwrap_or_else(|error| panic!("the size said: {error}"));
        self.client.wake_loop();
    }

    /// The middle of `HELD_CYCLES` cycles of the conductor, each with an image asked.
    fn middle_cycle(&mut self) -> Duration {
        let mut cycles = Vec::with_capacity(usize::try_from(HELD_CYCLES).unwrap_or(0));
        for _ in 0..HELD_CYCLES {
            self.serve();
            self.ask_images();
            let began = Instant::now();
            self.cycle();
            cycles.push(began.elapsed());
            thread::sleep(LOOK);
        }
        cycles.sort_unstable();
        cycles.get(cycles.len() / 2).copied().unwrap_or_default()
    }

    /// The period of the display of the bench.
    fn period_time(&self) -> Duration {
        Duration::from_nanos(self.period.0)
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
            assert!(
                crate::tests::joined(main).is_some(),
                "the loop of the windows ends"
            );
        }
    }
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
        "the stage added: {:?} {} {:?}",
        bench.host.board().state_of("present"),
        bench.status(),
        bench.host.board().state_of("gpu")
    );
    let presented = bench.presented(window, IMAGES);
    assert!(presented, "its images presented: {}", bench.status());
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
    // At rest: no image asked, the one presented handled by its thread.
    let shared = bench.shared_of(window);
    assert!(
        until_within(PATIENCE, LOOK, &mut || shared.in_flight.waiting() == 0),
        "the image handled"
    );
    let with_present = Bench::settled_strong_count(&device);
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    let without_present = Bench::settled_strong_count(&device);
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
        assert_eq!(
            bench
                .shared_of(window)
                .counters
                .lost(LostReason::ImageOverlap),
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
    let device = bench.strong_device();
    // Lent between two images: the list of the output may be lent, or its cell borrowed, by one
    // in flight; tried again, the list given back by the refusal.
    let mut foreign = Some(device.new_image_tapes());
    assert!(
        bench.until(|_| match foreign.take() {
            Some(tapes) => match device.lend_image_tapes(tapes) {
                Ok(()) => true,
                Err(back) => {
                    foreign = Some(back);
                    false
                }
            },
            None => true,
        }),
        "a list lent by another"
    );
    drop(device);
    assert!(
        bench.until(|bench| bench
            .output_of(window)
            .is_some_and(|(_, shared)| { shared.counters.lost(LostReason::ImageOverlap) > 0 })),
        "the image lost, counted"
    );
    let device = bench.strong_device();
    // Taken back once its cell is free: while it is lent, no image of the output lends its own.
    assert!(
        bench.until(|_| device.take_back_image_tapes().is_some()),
        "the list of the other taken back"
    );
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
    let shared = bench.shared_of(window);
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
        "the output rebuilt presents again: {}",
        bench.status()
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
    let shared = bench.shared_of(window);
    assert!(
        bench.until(|_| shared.capabilities().1 >= 1),
        "the capabilities read"
    );
    let ([formats, modes], _, changes) = shared.capabilities();
    assert_eq!(changes, 0, "nothing changed since the surface was made");
    assert!(formats > 0 && modes > 0, "what the surface announces");
}

/// A device without a watcher: no output is posed, `present.status` says it, and the gate is
/// never asked again of that device, however many points of service come. Fault seen failing:
/// the gate asked again at each point of service (the count of the gates asked climbs).
#[test]
fn an_unwatched_device_stops_the_outputs_without_a_loop() {
    let mut bench = Bench::new(true);
    let device = bench.strong_device();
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
        bench.until(|bench| bench
            .world
            .resource::<PresentState>()
            .ok()
            .and_then(|state| state.status(None).ok())
            .is_some_and(|status| status.device_unwatched)),
        "`present.status` says the device unwatched"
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
/// window stays. No fault of `present` reaches it: off, nothing of the module runs; the test
/// holds the contract of the host (no state of the module, no surface on the window).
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
    assert!(
        bench.until(|bench| bench
            .client
            .window(window)
            .is_ok_and(|view| view.holders == 1)),
        "the surface went, the window kept"
    );
    bench.switch_present(SwitchSense::On, ModuleState::On);
    assert!(
        bench.presented(window, 1),
        "a new surface presents on the same window"
    );
    let shared = bench.shared_of(window);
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
    let shared = bench.shared_of(window);
    let free = bench.middle_cycle();
    bench.hold_the_card(true);
    let held = bench.middle_cycle();
    // A stage that waits for the card waits at every cycle while it is held: the middle cycle
    // then takes the wait past the middle cycle measured with the card free. A loaded machine
    // slows a few cycles, never the middle one: the middle cycle stays under the free one and a
    // period.
    let period = bench.period_time();
    assert!(
        held < free + period,
        "the middle cycle took {held:?} the card held, {free:?} the card free"
    );
    // The bound reached: the images launched stop rising for a run of cycles.
    let mut rendered = OutputCounters::read(&shared.counters.rendered);
    let mut still = 0;
    let stopped = until_within(PATIENCE, LOOK, &mut || {
        bench.serve();
        bench.ask_images();
        bench.cycle();
        let now = OutputCounters::read(&shared.counters.rendered);
        still = if now == rendered { still + 1 } else { 0 };
        rendered = now;
        still >= STILL_CYCLES
    });
    assert!(stopped, "the images launched stop at the bound");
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
/// made again at the new size and its output with it, the card still held, as quickly as when the
/// card goes on: the chain before retires, nothing waits for the card to empty. The quickest of
/// a few resizes, the card held, stays within a period of the quickest, the card free. Fault seen
/// failing: the thread of presentation waiting, bounded, for the card to reach its last
/// presentation before it makes the chain again (each resize, the card held, takes that wait).
#[test]
fn resize_never_waits_for_gpu_idle() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let free = bench.resizes(window, &shared, RESIZED);
    let quickest_free = free.iter().min().copied().unwrap_or_default();
    let slowest_free = free.iter().max().copied().unwrap_or_default();
    bench.hold_the_card(true);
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
    // The first resize, the image in flight never reached: bounded on its own, never hidden
    // among quicker ones.
    let period = bench.period_time();
    let first = bench.timed_resize(window, &shared, RESIZED_HELD);
    assert!(
        first < slowest_free + period,
        "the first resize took {first:?} the card held, {slowest_free:?} at most the card free"
    );
    let held = bench
        .resizes(window, &shared, RESIZED)
        .into_iter()
        .min()
        .unwrap_or_default();
    assert_eq!(
        device
            .upgrade()
            .map(|device| device.completed(QueueRole::Main)),
        completed,
        "the card held all along"
    );
    assert!(
        held < quickest_free + period,
        "a resize took {held:?} the card held, {quickest_free:?} the card free"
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
        let mut bench = Bench::of(&Setup {
            gpu,
            ..Setup::new(true)
        });
        let window = bench.window();
        assert!(bench.presented(window, 1), "an image presented");
        assert_eq!(
            bench.status_of(window).map(|status| status.display_card),
            Some(said.to_owned())
        );
    }
}

/// A board of the outputs full (`frame.output.stage_requests_max` at one, two windows posed at
/// one point of service): the stage it sends back is asked again at the next point of service,
/// and no thread of presentation starts for that output meanwhile; both outputs present, none
/// failed, none restarted. Fault seen failing: the thread started without its stage, whose
/// surface is asked of a device never given (`present.surface_refused`, a restart counted).
#[test]
fn a_full_board_starts_no_thread_before_its_stage() {
    let mut bench = Bench::of(&Setup {
        stage_requests_max: 1,
        ..Setup::new(true)
    });
    // Both windows open before the module serves: it poses both at one point of service.
    let windows: Vec<WindowId> = (0..2)
        .map(|_| {
            bench
                .client
                .request_create(&window_spec())
                .unwrap_or_else(|error| panic!("a window: {error}"))
        })
        .collect();
    assert!(
        until_within(PATIENCE, LOOK, &mut || {
            bench.client.wake_loop();
            windows
                .iter()
                .all(|id| bench.client.window(*id).is_ok_and(|view| view.created))
        }),
        "the windows open"
    );
    for window in &windows {
        assert!(bench.presented(*window, 1), "{}", bench.status());
    }
    let state = bench
        .world
        .resource::<PresentState>()
        .unwrap_or_else(|error| panic!("{error}"));
    let status = state
        .status(None)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert!(
        status.stage_requests_refused >= 1,
        "the board sent one back"
    );
    assert_eq!(status.outputs.len(), windows.len(), "one output per window");
    for output in &status.outputs {
        assert_eq!(output.failure, None, "never failed");
        assert_eq!(output.restarts, 0, "never restarted");
    }
}

/// A display that never says its cadence, nor any other: the output takes the timer of
/// `present.fallback_refresh_hz`, poses its stage and presents. Fault seen failing: an output
/// without a period left unposed (never an image, and the service of the module asked again at
/// each lot).
#[test]
fn a_display_without_cadence_presents_at_the_fallback() {
    let mut bench = Bench::of(&Setup {
        cadence: None,
        ..Setup::new(true)
    });
    let window = bench.window();
    let presented = bench.presented(window, IMAGES);
    assert!(presented, "its images presented: {}", bench.status());
}

/// A surface is made in the first format of the standard range it carries: on a system whose
/// chain carries no 8-bit BGRA, in 8-bit RGBA, and its output with it; it presents. Fault seen
/// failing: the format written once for every surface (8-bit BGRA: the surface refused, the
/// output failed, nothing presented).
#[test]
fn the_format_is_chosen_among_those_the_surface_carries() {
    let mut bench = Bench::new(true);
    bench.announce_rgba_only(true);
    let window = bench.window();
    assert!(
        bench.presented(window, IMAGES),
        "presented in the format carried: {}",
        bench.status()
    );
    assert_eq!(
        bench.shared_of(window).output_format(),
        Some(t3dd_gpu::TextureFormat::Rgba8Unorm),
        "the output in the format of its surface"
    );
}

/// `present.output.reread` asks the system again what the surface carries: on a system that no
/// longer carries the format the surface was made with, the surface is configured again in the
/// first format of the standard range it carries, its output made again in it,
/// `present.hdr_changed` said for its window, `present.status` counts the change, and the output
/// presents on. Faults seen failing: the read that never asks the system (nothing changes, no
/// event); the configuration skipped (the output kept in the format before: no image presented
/// after, each copy refused).
#[test]
fn a_read_again_configures_the_surface_in_a_format_it_carries() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    assert_eq!(
        shared.output_format(),
        Some(t3dd_gpu::TextureFormat::Bgra8Unorm),
        "made in the first format preferred"
    );
    let listener = bench.listen(&["present.hdr_changed"]);
    bench.announce_rgba_only(true);
    assert!(
        bench.ask_reread(window),
        "the read asked of a thread that runs"
    );
    assert!(
        bench.until(|_| shared.capabilities().2 >= 1),
        "the change found: {}",
        bench.status()
    );
    assert_eq!(
        shared.output_format(),
        Some(t3dd_gpu::TextureFormat::Rgba8Unorm),
        "the output made again in the format carried"
    );
    let heard = bench.heard(&listener);
    let raw = window.raw();
    assert!(
        heard
            .iter()
            .any(|(topic, words)| *topic == "present.hdr_changed"
                && words[0] == u64::from(raw.index())
                && words[1] == u64::from(raw.generation().get())),
        "the change said for its window: {heard:?}"
    );
    let presented = OutputCounters::read(&shared.counters.presented);
    assert!(
        bench.presented(window, presented + IMAGES),
        "presents on in the new format: {}",
        bench.status()
    );
    assert_eq!(
        shared.state(),
        OutputState::Running,
        "never failed: {}",
        bench.status()
    );
}

/// The mode in service follows `present.mode` and what the surface carries, and is said: on the
/// reference, which carries every mode and reads no signal of the display, `auto` takes the
/// mailbox, said with its reason by `present.status`; `fifo` applied while the output runs is set
/// on the surface by its thread and said by `present.mode_changed`. Faults seen failing: the
/// surface left with the mode its realization chose (`fifo`, said by `present.status`); the
/// setting not followed while the output runs (no event, the mode before kept).
#[test]
fn the_mode_follows_the_setting_and_is_said() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let status = bench
        .status_of(window)
        .unwrap_or_else(|| panic!("a status"));
    assert_eq!(status.mode_asked, "auto");
    assert_eq!(status.mode.as_deref(), Some("mailbox"), "{status:?}");
    assert_eq!(status.mode_reason.as_deref(), Some("no_display_signal"));
    assert_eq!(status.surface_mode.as_deref(), Some("mailbox"));
    let listener = bench.listen(&["present.mode_changed"]);
    let shared = bench.shared_of(window);
    shared.apply(&crate::settings::PresentBaseSettings {
        mode: crate::settings::ModeChoice::Fifo,
        ..crate::settings::PresentBaseSettings::default()
    });
    shared.wake();
    assert!(
        bench.until(|bench| bench
            .status_of(window)
            .is_some_and(|status| status.surface_mode.as_deref() == Some("fifo"))),
        "fifo set on the surface: {}",
        bench.status()
    );
    let status = bench
        .status_of(window)
        .unwrap_or_else(|| panic!("a status"));
    assert_eq!(status.mode.as_deref(), Some("fifo"));
    assert_eq!(status.mode_reason.as_deref(), Some("chosen"));
    let heard = bench.heard(&listener);
    assert!(
        heard
            .iter()
            .any(|(topic, words)| *topic == "present.mode_changed"
                && words[2] == u64::from(crate::settings::ModeChoice::Fifo as u8)),
        "the change said: {heard:?}"
    );
}

/// `present.status` says the images in flight asked and kept, and why: `auto` keeps one until its
/// rule; `two` keeps two on a device whose rings hold three, and one on a device reserved for two,
/// held under `gpu.images_in_flight_capacity`, as the module read it from the device. Fault seen
/// failing: the capacity of the device never read (two kept on a device reserved for two: none
/// left for the image recorded).
#[test]
fn the_images_in_flight_are_said_and_held_under_the_device() {
    let two = crate::settings::PresentBaseSettings {
        images_in_flight: crate::settings::InFlightChoice::Two,
        ..crate::settings::PresentBaseSettings::default()
    };
    for (capacity, kept, reason) in [
        (None, 2, "chosen"),
        (
            Some(crate::settings::MOST_IN_FLIGHT),
            1,
            "held_under_gpu.images_in_flight_capacity",
        ),
    ] {
        let mut bench = Bench::of(&Setup {
            in_flight_capacity: capacity,
            ..Setup::new(true)
        });
        let window = bench.window();
        assert!(bench.presented(window, 1), "an image presented");
        let status = bench
            .status_of(window)
            .unwrap_or_else(|| panic!("a status"));
        assert_eq!(
            (
                status.in_flight_asked.as_str(),
                status.in_flight_effective,
                status.in_flight_reason.as_str()
            ),
            ("auto", 1, "auto_one_until_the_rule"),
            "{capacity:?}"
        );
        let shared = bench.shared_of(window);
        shared.apply(&two);
        // The layer bound aside: this test reads the bound of the device.
        shared.set_layer_images(0);
        let status = bench
            .status_of(window)
            .unwrap_or_else(|| panic!("a status"));
        assert_eq!(
            (
                status.in_flight_asked.as_str(),
                status.in_flight_effective,
                status.in_flight_reason.as_str()
            ),
            ("two", kept, reason),
            "{capacity:?}"
        );
    }
}

/// An output whose surface the card refuses at each start fails at each start: after each failure
/// the module poses `present.output.run` with `reason = failure`, applied at the next boundary of
/// the commands, which counts the restart; `present.output.max_restarts` restarts and not one
/// more, each said by `present.output_restarted` (its cause, the count) and to the journal, each
/// failure by `present.output_failed` (its cause, the count, the bound, whether a restart
/// follows); then the output stays failed, `present.status` says the cause, the count and the
/// command; `present.output.run` asked from outside starts it again from a base, and it presents;
/// a stop of the module poses no restart. Faults seen failing: the restart made by the module
/// itself without the command (no call applied: the command never posed, its count never read);
/// the bound not read before posing (a fourth restart); the journal line left out.
#[test]
fn failed_output_restarts_through_its_command() {
    use t3dd_platform::WindowId as Window;

    let mut bench = Bench::new(true);
    let listener = bench.listen(&["present.output_failed", "present.output_restarted"]);
    let handoff = Arc::clone(
        &bench
            .world
            .resource::<PresentState>()
            .unwrap_or_else(|error| panic!("{error}"))
            .shared
            .handoff,
    );
    handoff
        .refuse_surfaces
        .store(true, core::sync::atomic::Ordering::Release);
    let journal_before = t3dd_journal::newest_sequence();
    let window: Window = bench.window();
    let bound = crate::settings::PresentOutputSettings::default().max_restarts;
    let mut heard = Vec::new();
    let raw = window.raw();
    let of_window = |words: &[u64; EVENT_WORDS]| {
        words[0] == u64::from(raw.index()) && words[1] == u64::from(raw.generation().get())
    };
    let cause = crate::module::cause_of(Some(crate::codes::SURFACE_REFUSED));
    // Every failure said, the last without a restart.
    assert!(
        bench.until(|bench| {
            heard.extend(bench.heard(&listener));
            heard.iter().any(|(topic, words)| {
                *topic == "present.output_failed" && of_window(words) && words[5] == 0
            })
        }),
        "the output stays failed past its bound: {} {heard:?}",
        bench.status()
    );
    let failed: Vec<_> = heard
        .iter()
        .filter(|(topic, words)| *topic == "present.output_failed" && of_window(words))
        .map(|(_, words)| *words)
        .collect();
    let restarted: Vec<_> = heard
        .iter()
        .filter(|(topic, words)| *topic == "present.output_restarted" && of_window(words))
        .map(|(_, words)| *words)
        .collect();
    assert_eq!(
        failed.len(),
        usize::try_from(bound + 1).unwrap_or(usize::MAX),
        "each failure said: {failed:?}"
    );
    assert_eq!(
        restarted.len(),
        usize::try_from(bound).unwrap_or(usize::MAX),
        "each restart said, not one more: {restarted:?}"
    );
    for (rank, words) in failed.iter().enumerate() {
        let counted = u64::try_from(rank).unwrap_or(u64::MAX);
        assert_eq!(words[2], cause, "the cause of the failure");
        assert_eq!(words[3], counted, "the restarts counted");
        assert_eq!(words[4], u64::from(bound), "the bound");
        assert_eq!(
            words[5],
            u64::from(counted < u64::from(bound)),
            "a restart follows"
        );
    }
    for (rank, words) in restarted.iter().enumerate() {
        assert_eq!(words[2], cause, "the cause of the failure");
        assert_eq!(
            words[3],
            u64::try_from(rank + 1).unwrap_or(u64::MAX),
            "counted"
        );
        assert_eq!(words[5], 1, "after a failure");
    }
    assert!(
        bench.commands_applied >= bound,
        "each restart applied as the command: {} calls",
        bench.commands_applied
    );
    let status = bench
        .status_of(window)
        .unwrap_or_else(|| panic!("a status"));
    assert_eq!(status.state, "failed");
    assert_eq!(status.failure.as_deref(), Some("present.surface_refused"));
    assert_eq!(status.restarts_counted, bound);
    assert!(
        status
            .restart_with
            .as_deref()
            .is_some_and(|command| command.starts_with("present.output.run")),
        "the command that starts it again: {status:?}"
    );
    assert!(t3dd_journal::test_support::settle_within(PATIENCE));
    let said = |text: &str| {
        t3dd_journal::test_support::count_after(
            journal_before,
            Some(crate::module::PRESENT_CHANNEL),
            text,
        )
        .0
    };
    assert_eq!(
        said("starts again after its failure (present.surface_refused)"),
        usize::try_from(bound).unwrap_or(usize::MAX),
        "each restart written to the journal"
    );
    // Asked from outside: a base for its count, and it presents.
    handoff
        .refuse_surfaces
        .store(false, core::sync::atomic::Ordering::Release);
    {
        let state = bench
            .world
            .resource::<PresentState>()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(state.restart(window, false).is_ok_and(|asked| asked.asked));
    }
    assert!(
        bench.presented(window, 1),
        "presents once started again from outside: {}",
        bench.status()
    );
    let status = bench
        .status_of(window)
        .unwrap_or_else(|| panic!("a status"));
    assert_eq!(status.restarts_counted, 0, "a base for its count");
    // A stop poses no restart.
    let _ = bench.heard(&listener);
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    for _ in 0..STILL_CYCLES {
        bench.serve();
        bench.apply_commands();
    }
    assert!(
        bench.heard(&listener).is_empty(),
        "nothing failed nor restarted at the stop"
    );
}
