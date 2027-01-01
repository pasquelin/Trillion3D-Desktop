//! The tests of the module `present` served by a real host and led by a real conductor
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/031-presentation-plan-de-tests-et-de-mesures.md` §12): the module `gpu` on the reference
//! backend and the module `present` in a host of the modules, whose points of service lend the
//! board of the outputs of a conductor; the reference loop of the windows on a thread of its own,
//! standing for the main thread, its state placed in the world as the module `window` places it.

mod consumers;
#[cfg(target_vendor = "apple")]
mod display_signal;

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::Instant;

mod final_pass;
mod painted;

use crate::settings::PresentBaseSettings;

use t3dd_base::NO_MODULES;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, name_key, until_within};
use t3dd_base::{
    HostKind, HostProfile, HostSet, MonotonicClock, NanoDuration, Nanos, Rate, TrackId,
};
use t3dd_command::test_support::{Heard, test_registry_builder};
use t3dd_command::{Capabilities, HostFacts};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameConductor, FrameSettings, OutputBoard, OutputId,
    ParkWaiter, RunOwner, ServiceBundle, ServiceDemand, ServiceSource,
};
use t3dd_frame::settings::OutputBoardSettings;
use t3dd_gpu::conformance::{open_reference, service_point};
use t3dd_gpu::{
    BackendChoice, BackgroundSubmit, CardStep, GpuBackend, GpuDevice, GpuModule, GpuSettings,
    HandleKind, HandleWord, PassHeader, QueueRole, Resolved, TextureCopy, TextureRegion,
    module_device,
};
use t3dd_module::test_support::{self, PrepareGiven, host_values, types_of};
use t3dd_module::{
    ChangeCause, ModuleHost, ModuleState, PresentModule, ServeLent, ServeReport, ServiceContext,
    Switch, SwitchSense,
};
use t3dd_platform::conformance::{
    NativeLog, OwnedEvent, ask_leave, declare_window_state, one_display, place_window_state,
};
use t3dd_platform::{NativeWindowId, WindowClient, WindowId};
use t3dd_render_graph::graphs::{OutputFacts, TrialState};
use t3dd_render_graph::test_support::timing_images;
use t3dd_render_graph::{
    ContributionId, CurrentTexture, DeclaredResource, FirstEntry, ImageFacts, ImportedTexture,
    OutputImage, PassContext, PassRecord, PassSet, PassSetBuilder, RecordFault, RenderGraphState,
    RenderGraphs, RenderOutputId, Stamp, TextureCell, Use, UseToken,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::{TEST_SAVES_SOURCE, test_settings_service};
use t3dd_settings::{FactSet, SettingSetValue, SettingValue, SettingsBuilder};
use t3dd_tasks::{AttachedRole, CoreOccupancy, RunOutcome, Scheduler};
use t3dd_topology::test_support::one_level_machine;

use crate::commands::PresentState;
use crate::commands::{PresentOutputRereadCommand, PresentOutputRunCommand};
use crate::counters::{LostReason, OutputCounters};
use crate::module::DeviceFound;
use crate::stage::{OutputShared, OutputState};
use crate::tests::{
    HZ, SIZE, pattern_in, period, period_at, presented_and_lost, reference_loop,
    test_texture_desc_in, window_spec,
};

/// The module `gpu` on the reference backend alone.
static GPU: GpuModule = GpuModule::new(&[], Some(t3dd_gpu::reference::REFERENCE_REALIZATION));
static PRESENT_GPU: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &GPU,
);
/// The module `gpu` on the reference backend of an API that keeps layouts of images, whatever the
/// platform of the tests.
static GPU_WITH_LAYOUTS: GpuModule = GpuModule::new(
    &[],
    Some(t3dd_gpu::Realization {
        backend: BackendChoice::Reference,
        make: |_| t3dd_gpu::reference::reference_of(t3dd_gpu::ApiFamily::Vulkan),
    }),
);
static PRESENT_GPU_WITH_LAYOUTS: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &GPU_WITH_LAYOUTS,
);
/// The module `gpu` on the reference backend whose adapter the listing says drives the display of
/// the tests.
static GPU_OF_THE_DISPLAY: GpuModule = GpuModule::new(
    &[],
    Some(t3dd_gpu::Realization {
        backend: BackendChoice::Reference,
        make: drives_the_display_of_the_tests,
    }),
);
static PRESENT_GPU_OF_THE_DISPLAY: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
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
static PRESENT_RENDER_GRAPH: PresentModule = PresentModule::new(
    t3dd_render_graph::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &t3dd_render_graph::MODULE,
);
static PRESENT_PRESENT: PresentModule = PresentModule::new(
    crate::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0, t3dd_render_graph::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &crate::module::MODULE,
);

/// Fixed (test): the threads of their own the host gives its modules.
const MAX_DEDICATED_THREADS: usize = 16;
/// Fixed (test): the waits of the conductor a window of precision reads.
const WINDOW: NonZeroUsize = NonZeroUsize::MIN;
/// Fixed (test): the points of service a device refused for want of a watcher is not asked
/// again in.
const UNWATCHED_POINTS: u32 = 10;
/// Fixed (test): the images a test waits for.
const IMAGES: u64 = 4;
/// Fixed (test): the cycles of the conductor played while the card is held.
const HELD_CYCLES: u32 = 32;
/// Fixed (test): the gap between two cycles of the conductor timed while the card is held
/// (`HELD_CYCLES`), and between two lots played while an image is held waiting (`HELD_LOTS`): the
/// cadence of those steps, which leaves the threads of presentation a turn between two, where
/// they would pose a value if they wrongly took the turn for a safe point.
const HELD_STEP_GAP: Duration = Duration::from_millis(1);
/// Fixed (test): the time between the two reads of the references to the device that must agree
/// to say them settled: long enough for a gate entered for a moment to be left between them.
const SETTLED_APART: Duration = Duration::from_millis(1);
/// Fixed (test): the cycles in a row without a new image that say the bound reached.
const STILL_CYCLES: u32 = 8;
/// Fixed (test): the lots played while an image is held waiting, the value of a setting still
/// waiting after them.
const HELD_LOTS: u32 = 8;
/// Fixed (test): the resizes timed, the card free then held: the quickest of each compared.
const RESIZES: u32 = 4;
/// Fixed (test): the first resizes timed with an image in flight the card never reaches, one per
/// image held: the quickest compared, as the quickest of the others. The least of repeated times
/// is the one a loaded machine does not lengthen (the note of `timeit` in the library of Python;
/// Chen and Revels, « Robust benchmarking in noisy environments », 2016): a single time, lengthened
/// by the other work of the machine, failed the test once in a few hundred runs at a load of a
/// hundred, the code right. Even, so that the window ends at its first size.
const FIRST_RESIZES: u32 = 4;
/// Fixed (test): the size a window is resized to.
const RESIZED: [u32; crate::PAIR] = [96, 72];
/// Fixed (test): the size a window is resized to while the card is held.
const RESIZED_HELD: [u32; crate::PAIR] = [80, 60];

/// Fixed (test): the sizes a window takes one after the other.
const SIZES: u32 = 20;
/// Fixed (test): the recordings that fail while each finds its output replaced: past the images a
/// form on trial may lose.
const REPLACED: u32 = 3;
/// Fixed (test): every recording fails.
const ALL_FAIL: u32 = u32::MAX;
/// Fixed (test): the contribution of another module than `present`.
const OTHER_CONTRIBUTION: ContributionId = ContributionId(1);
/// Fixed (test): the name of its pass.
const OTHER_PASS: &str = "test_other";

/// Fixed (test): the events a read takes at most.
const EVENTS_READ: usize = 64;

/// What the module says of an output: its stage (number, generation), and its shared state.
type OutputSeen = (Option<(OutputId, u32)>, Arc<OutputShared>);

/// The settings service of the game, its registry holding the sets of the module `present`, with
/// the values `launch`, the arguments of a command line, gives them.
fn present_settings(launch: &[&str]) -> SettingsService {
    let mut builder = SettingsBuilder::new(NO_MODULES, HostKind::Game, HostProfile::Headless);
    for set in crate::module::SETTING_SETS {
        builder
            .add_set(crate::MODULE_NAME, set)
            .unwrap_or_else(|error| panic!("the settings: {error}"));
    }
    let read = t3dd_settings::file::read_command_line(
        launch,
        builder.decl_index(),
        &t3dd_settings::RegistrySettings::default(),
    );
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    builder.add_command_line(&read.settings);
    let (registry, _) = builder
        .freeze()
        .unwrap_or_else(|error| panic!("the settings: {error}"));
    test_settings_service(registry, TEST_SAVES_SOURCE)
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
    /// What the reference loop does natively.
    log: NativeLog,
    main: Option<JoinHandle<()>>,
    now: Nanos,
    /// The period of the display of the tests.
    period: NanoDuration,
    /// The image every output shows, made once per format an output takes.
    shown: Vec<(t3dd_gpu::TextureFormat, t3dd_gpu::TextureId)>,
    /// The format the image shown is given in; `None`, the output's, as a producer reads it.
    shown_format: Option<t3dd_gpu::TextureFormat>,
    /// Whether the producer of the tests gives its image at each look; `false`, it gives nothing
    /// new.
    producing: bool,
    /// Whether each look asks an image of every stage; `false`, the system alone asks one.
    asking: bool,
    /// The registry of the commands, whose events a test listens to.
    commands: Arc<t3dd_command::Registry>,
    /// The service lot that applies the calls of the commands to the world, as node S2 does.
    lot: t3dd_command::test_support::TestServiceLot,
    /// The calls of global commands the lot applied.
    commands_applied: u32,
    /// The person who calls the commands of a test, at a terminal of the machine.
    person: t3dd_command::CallSource,
    /// The answers to other calls met while looking for one.
    answers: t3dd_command::test_support::KeptAnswers,
    /// The settings of the module `present`, which a test writes as the session does.
    settings: SettingsService,
    /// The runs of the conductor that failed.
    failures: FailedRuns,
    // Last: the threads attached and the graphs go before it.
    scheduler: Scheduler,
}

/// The facade of a conductor without services, which keeps the runs that failed, as the host is told
/// them.
#[derive(Default)]
struct FailedRuns(Vec<(RunOwner, RunOutcome)>);

impl ServiceSource for FailedRuns {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn run_failed(&mut self, owner: RunOwner, outcome: RunOutcome) {
        self.0.push((owner, outcome));
    }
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
    /// `render_graph.trial.lost_images`; `None`, its default.
    trial_lost_images: Option<u32>,
    /// `gpu.upload.bytes_per_image`; `None`, the rule of the budget.
    upload_bytes: Option<u64>,
    /// The arguments of the command line that launched the game.
    launch: &'static [&'static str],
    /// The modules of the test, beside those of the bench.
    more: &'static [&'static PresentModule],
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
            trial_lost_images: None,
            upload_bytes: None,
            launch: &[],
            more: &[],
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
            &one_level_machine(t3dd_topology::test_support::TEST_CORES),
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
        let mut modules = vec![setup.gpu, &PRESENT_RENDER_GRAPH, &PRESENT_PRESENT];
        modules.extend_from_slice(setup.more);
        let mut host = ModuleHost::declare(
            &modules,
            NO_MODULES,
            host_values(MAX_DEDICATED_THREADS),
            clock,
        )
        .unwrap_or_else(|error| panic!("the host: {error}"));
        let mut builder = test_registry_builder(
            NO_MODULES,
            HostFacts {
                capabilities: Capabilities::GPU,
                ..HostFacts::for_tests()
            },
        );
        builder
            .add_set(&t3dd_command::CORE_SET)
            .unwrap_or_else(|error| panic!("the commands of the foundation: {error}"));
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
        if let Some(lost_images) = setup.trial_lost_images {
            settings.push(Box::new(
                t3dd_render_graph::settings::RenderGraphTrialSettings { lost_images },
            ));
        }
        if setup.upload_bytes.is_some() {
            settings.push(Box::new(t3dd_gpu::GpuUploadSettings {
                bytes_per_image: setup.upload_bytes,
                ..t3dd_gpu::GpuUploadSettings::default()
            }));
        }
        let own_settings = present_settings(setup.launch);
        // As a host lends them to its modules.
        if let Some(base) = own_settings
            .registry()
            .current(PresentBaseSettings::DECL, None)
            .and_then(|values| t3dd_reflect::value_as::<PresentBaseSettings>(values))
        {
            settings.push(Box::new(base.clone()));
        }
        let facts = FactSet::new();
        let given = PrepareGiven {
            facts: &facts,
            settings: &settings,
            clock,
        };
        test_support::prepare(&mut host, &scheduler, &commands, &given, &|name| {
            setup.present_on || name != crate::MODULE_NAME
        })
        .unwrap_or_else(|error| panic!("the preparation: {error}"));
        let mut types = types_of(&host);
        declare_window_state(&mut types);
        let mut world = test_world(types).unwrap_or_else(|error| panic!("the world: {error}"));
        place_window_state(&mut world, &client).unwrap_or_else(|error| panic!("{error}"));
        let now = conductor.time();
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
            shown: Vec::new(),
            shown_format: None,
            producing: true,
            asking: true,
            commands,
            lot,
            commands_applied: 0,
            person: t3dd_command::test_support::local_person(false),
            answers: t3dd_command::test_support::KeptAnswers::default(),
            settings: own_settings,
            failures: FailedRuns::default(),
            scheduler,
        };
        assert_eq!(bench.serve().failed, 0, "the modules install");
        bench
    }

    /// One point of service of the host, lending the board.
    fn serve(&mut self) -> ServeReport {
        self.serve_lent(false)
    }

    /// One point of service of the host, lending the board, and the settings with `settings`.
    fn serve_lent(&mut self, settings: bool) -> ServeReport {
        let wanted = self.host.board().wanted_generation();
        self.host.graphs_in_force(wanted);
        self.host.serve(
            &mut ServiceContext {
                track: TrackId::MAIN,
                world: &mut self.world,
                output: Some(&self.board),
            },
            ServeLent {
                settings: settings.then_some(&mut self.settings),
                budget: None,
            },
        )
    }

    /// Writes `value` to the setting `name` as the session does.
    fn write(&mut self, name: &str, value: SettingValue) {
        t3dd_settings::test_support::write_in_session(
            &mut self.settings,
            &self.commands,
            name,
            value,
        )
        .unwrap_or_else(|said| panic!("{said}"));
    }

    /// Writes `value` to the setting `name` as the session does, then gives the pass to a point
    /// of service, as node S3 takes it: the module told by `settings_changed`.
    fn change_setting(&mut self, name: &str, value: SettingValue) {
        self.write(name, value);
        let report = self.serve_lent(true);
        assert_eq!(report.settings_told, 1, "{name} told to the module");
    }

    /// A lot of service of the main track, at its instant `at`: node S1 applies what waits in
    /// the queue of the settings (a target said reloaded) and `write` when given, as the session
    /// writes it, the pass closes, then node S3 serves the host, lent the settings.
    fn settings_lot(&mut self, at: u64, write: Option<(&str, SettingValue)>) -> ServeReport {
        self.settings.begin_lot(Nanos(at), &self.commands);
        self.settings.apply_waiting();
        match write {
            Some((name, value)) => self.write(name, value),
            None => drop(self.settings.close_pass(&self.commands)),
        }
        self.serve_lent(true)
    }

    /// The value of the setting `name` that runs, as the registry holds it.
    fn running(&self, name: &str) -> Option<SettingValue> {
        let registry = self.settings.registry();
        let key = t3dd_settings::test_support::setting_key(registry.decl_index(), name);
        registry
            .running(key, t3dd_settings::Address::Common)
            .cloned()
    }

    /// The images of the layer the surface of the output of `window` was last made with.
    fn made_images(&self, window: WindowId) -> u32 {
        self.world
            .resource::<PresentState>()
            .ok()
            .and_then(|state| {
                state
                    .shared
                    .outputs()
                    .iter()
                    .find(|record| record.window == window)
                    .map(|record| record.entry.made_images())
            })
            .unwrap_or_else(|| panic!("an output"))
    }

    /// One cycle of the conductor, one period later.
    fn cycle(&mut self) {
        self.now = self.now.saturating_add(self.period);
        self.cycle_now();
    }

    /// One cycle of the conductor at the instant of the last one.
    fn cycle_now(&mut self) {
        self.conductor
            .cycle(&self.scheduler, &mut self.failures, self.now)
            .unwrap_or_else(|error| panic!("a cycle: {error}"));
    }

    /// Serves and cycles until `done`, at most `TEST_WAIT_LIMIT`.
    fn until(&mut self, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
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

    /// Gives every output an image to show in the format of its output, as a producer does: read
    /// at each look, the image of each format made once on the device of the module.
    fn show_everywhere(&mut self) {
        if !self.producing {
            return;
        }
        let records: Vec<_> = {
            let Ok(state) = self.world.resource::<PresentState>() else {
                return;
            };
            state
                .shared
                .outputs()
                .iter()
                .map(|record| Arc::clone(&record.shared))
                .collect()
        };
        for shared in records {
            let Some(format) = self.shown_format.or_else(|| shared.output_format()) else {
                continue;
            };
            if let Some(shown) = self.shown_in(format) {
                shared.show(Some((shown, SIZE, format)));
            }
        }
    }

    /// The image shown in `format`, made at its first use on the device of the module.
    fn shown_in(&mut self, format: t3dd_gpu::TextureFormat) -> Option<t3dd_gpu::TextureId> {
        if let Some((_, shown)) = self.shown.iter().find(|(made, _)| *made == format) {
            return Some(*shown);
        }
        let device = self.device_found().and_then(|weak| weak.upgrade())?;
        let made = device
            .create_texture(&test_texture_desc_in(SIZE, format), None)
            .unwrap_or_else(|error| panic!("the image shown: {error}"));
        self.shown.push((format, made));
        Some(made)
    }

    /// Asks an image of every stage added, as the system asks one: no track publishes news here.
    fn ask_images(&self) {
        if !self.asking {
            return;
        }
        let Ok(state) = self.world.resource::<PresentState>() else {
            return;
        };
        let requests = self.board.image_requests();
        for record in state.shared.outputs().iter() {
            if let Some((stage, _)) = record.stage {
                requests.request(stage);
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

    /// Whether the output of `window` has its stage: the board answered and the module published
    /// it.
    fn has_stage(&self, window: WindowId) -> bool {
        self.output_of(window)
            .is_some_and(|(stage, _)| stage.is_some())
    }

    /// The stage of the output of `window`, once added; `None` when it is not within
    /// `TEST_WAIT_LIMIT`.
    fn stage_added(&mut self, window: WindowId) -> Option<(OutputId, u32)> {
        self.until(|bench| bench.has_stage(window));
        self.output_of(window).and_then(|(stage, _)| stage)
    }

    /// The shared state of the output of `window`.
    fn shared_of(&self, window: WindowId) -> Arc<OutputShared> {
        self.output_of(window)
            .map(|(_, shared)| shared)
            .unwrap_or_else(|| panic!("an output"))
    }

    /// The entry of `window`, by which a test hides it.
    #[track_caller]
    fn entry_of(&self, window: WindowId) -> Arc<crate::handoff::WindowEntry> {
        self.present_shared()
            .outputs()
            .iter()
            .find(|record| record.window == window)
            .map(|record| Arc::clone(&record.entry))
            .unwrap_or_else(|| panic!("the entry of the window"))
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

    /// Waits until the output of `window`, of the shared state `shared`, presented `images`
    /// images more than it has now.
    fn presents_more(&mut self, window: WindowId, shared: &OutputShared, images: u64) -> bool {
        let presented = OutputCounters::read(&shared.counters.presented);
        self.presented(window, presented + images)
    }

    /// Waits until `IMAGES` images more of the output of the shared state `shared` say nothing
    /// shown.
    fn shows_nothing_more(&mut self, shared: &OutputShared) -> bool {
        let empty = OutputCounters::read(&shared.counters.empty);
        self.until(|_| OutputCounters::read(&shared.counters.empty) >= empty + IMAGES)
    }

    /// Fails unless the output of `window`, of the shared state `shared`, presents on, no image
    /// of it ever lost.
    #[track_caller]
    fn assert_presents_without_loss(&mut self, window: WindowId, shared: &OutputShared) {
        assert!(
            self.presents_more(window, shared, 1),
            "the output presents on"
        );
        assert_eq!(presented_and_lost(&shared.counters).1, 0, "no image lost");
    }

    /// Fails unless the output of `window`, of the shared state `shared`, keeps the stage `stage`
    /// (never added again) and presents on, no image of it ever lost.
    #[track_caller]
    fn assert_presents_on(
        &mut self,
        window: WindowId,
        shared: &OutputShared,
        stage: Option<(OutputId, u32)>,
    ) {
        assert_eq!(
            self.output_of(window).map(|(now, _)| now),
            Some(stage),
            "the same stage: never added again"
        );
        self.assert_presents_without_loss(window, shared);
    }

    /// Cycles, no image asked, until every image launched for the output of `window` came home and
    /// is counted in `rendered`, however late the machine returns it.
    #[track_caller]
    fn images_come_home(&mut self, window: WindowId) {
        let Some((Some((stage, _)), shared)) = self.output_of(window) else {
            panic!("a stage");
        };
        let home = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            self.cycle();
            let launched = self.conductor.output_images(stage).map(|images| images.0);
            launched == Some(OutputCounters::read(&shared.counters.rendered))
        });
        assert!(home, "an image out never comes home: {}", self.status());
    }

    /// Whether the images launched for the output of the shared state `shared` stop rising for a run
    /// of cycles, one `asked` at each or not, within `TEST_WAIT_LIMIT`.
    fn comes_to_rest(&mut self, shared: &OutputShared, asked: bool) -> bool {
        let mut rendered = OutputCounters::read(&shared.counters.rendered);
        let mut still = 0;
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            self.serve();
            if asked {
                self.ask_images();
            }
            self.cycle();
            let now = OutputCounters::read(&shared.counters.rendered);
            still = if now == rendered { still + 1 } else { 0 };
            rendered = now;
            still >= STILL_CYCLES
        })
    }

    /// Holds the main queue of the reference device of the module `gpu` (`held`), or lets it
    /// go and brings the card to every value submitted: held, a submission executes but the card
    /// never reaches its value.
    fn hold_the_card(&self, held: bool) {
        let device = self.strong_device();
        let main = device.queues().native(QueueRole::Main);
        let reference = Self::reference(&device);
        reference.hold_queue(main, held);
        if !held {
            reference.simulate_progress(main, u64::MAX);
        }
    }

    /// Makes the surfaces of the reference device of the module `gpu` announce a chain without
    /// 8-bit BGRA (`on`), from their next making or read of their capabilities, or every format
    /// again: a system that changes what a surface carries.
    fn announce_rgba_only(&self, on: bool) {
        Self::reference(&self.strong_device()).announce_rgba_only(on);
    }

    /// The realization of `device`, the reference.
    fn reference(device: &GpuDevice) -> &t3dd_gpu::reference::ReferenceDevice {
        device
            .realization()
            .downcast_ref::<t3dd_gpu::reference::ReferenceDevice>()
            .unwrap_or_else(|| panic!("the reference device"))
    }

    /// Calls `name` with `args` as a person at a terminal: its envelope, at once or once the
    /// service lot of the bench applied it.
    fn call(&mut self, name: &str, args: &str) -> Box<t3dd_command::Envelope> {
        let invocation = match self.commands.call(
            &mut self.person,
            t3dd_command::CallRequest::json(name, args),
        ) {
            t3dd_command::CallTicket::Ready(envelope) => return envelope,
            t3dd_command::CallTicket::Queued(invocation) => invocation,
        };
        let mut answered = None;
        assert!(
            self.until(|bench| {
                answered = bench.answers.take(&bench.commands, invocation);
                answered.is_some()
            }),
            "{name} answered"
        );
        answered.unwrap_or_else(|| panic!("{name} answered"))
    }

    /// Calls `present.output.reread` or `present.output.run` (`name`) with `args` through the
    /// registry, as any caller does: whether it was asked of its output.
    fn ask_of_output(&mut self, name: &str, args: &str) -> bool {
        let envelope = self.call(name, args);
        t3dd_command::test_support::result_of::<crate::commands::OutputAsked>(name, &envelope)
            .unwrap_or_else(|said| panic!("{said}"))
            .asked
    }

    /// The commands the card skipped as faulty since the device opened, as `gpu.status` says.
    fn faulty_commands(&mut self) -> u64 {
        let envelope = self.call("gpu.status", "{}");
        let json = t3dd_command::test_support::envelope_json(&self.commands, &envelope);
        // A count of 64 bits is written as a string.
        json["result"]["encode"]["skipped"]["faulty"]
            .as_str()
            .and_then(|count| count.parse().ok())
            .unwrap_or_else(|| panic!("the faulty commands in {json}"))
    }

    /// What `present.status` says of the output of `window`, which has one.
    fn status_now(&self, window: WindowId) -> crate::commands::OutputStatus {
        self.status_of(window).unwrap_or_else(|| panic!("a status"))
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

    /// Hears the events `topics` of the module, from now on.
    fn listen(&self, topics: &[&str]) -> Heard {
        Heard::of(&self.commands, topics).unwrap_or_else(|error| panic!("the events: {error}"))
    }

    /// The events `heard` since its last read: the rank of each topic among those heard, and its
    /// words.
    fn heard(&self, heard: &mut Heard) -> Vec<(usize, t3dd_command::EventPayload)> {
        heard.since(&self.commands, EVENTS_READ)
    }

    /// The device `present` finds: that of the module `gpu`, unless the test said another.
    fn device_found(&self) -> Option<Weak<GpuDevice>> {
        let device = module_device(&self.world);
        let Some(module) = crate::module::present_outputs(&self.world) else {
            return device;
        };
        module.device_found.locked().over(device)
    }

    /// Makes `present` find `found` at its next point of service; the producer makes its images
    /// again, on that device.
    fn find_device(&mut self, found: DeviceFound) {
        self.shown.clear();
        let module = self.present_shared();
        *module.device_found.locked() = found;
        module.ask_service_for_tests();
    }

    /// Whether the output of `window` presents on `device`, by an output of the graph other than
    /// `before`, whose form drew.
    fn drawn_on(
        &self,
        window: WindowId,
        device: &Weak<GpuDevice>,
        before: Option<RenderOutputId>,
    ) -> bool {
        let graph = self.graph_of(window);
        graph.is_some()
            && graph != before
            && self.listed(window).graph_state.as_deref() == Some("in_force")
            && self
                .entry_of(window)
                .access()
                .is_some_and(|access| access.same_device(device))
            && OutputCounters::read(&self.shared_of(window).counters.presented) > 0
    }

    /// The device `present` finds, which there is.
    fn device(&self) -> Weak<GpuDevice> {
        self.device_found()
            .unwrap_or_else(|| panic!("the module gpu opened its device"))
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
        let settled = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            let before = count;
            thread::sleep(SETTLED_APART);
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

    /// The middle of `HELD_CYCLES` cycles of the conductor, each with an image asked while `asking`.
    fn middle_cycle(&mut self) -> Duration {
        let mut cycles = Vec::with_capacity(usize::try_from(HELD_CYCLES).unwrap_or(0));
        for _ in 0..HELD_CYCLES {
            self.serve();
            self.ask_images();
            let began = Instant::now();
            self.cycle();
            cycles.push(began.elapsed());
            thread::sleep(HELD_STEP_GAP);
        }
        cycles.sort_unstable();
        cycles.get(cycles.len() / 2).copied().unwrap_or_default()
    }

    /// The period of the display of the bench.
    fn period_time(&self) -> Duration {
        Duration::from_nanos(self.period.0)
    }

    /// Reads or changes the outputs of the graph of rendering by `act`.
    fn with_graphs<R>(&mut self, act: impl FnOnce(&mut RenderGraphs) -> R) -> R {
        let mut state = self
            .world
            .resource_mut::<RenderGraphState>()
            .unwrap_or_else(|error| panic!("the module render_graph: {error}"));
        act(&mut state.graphs)
    }

    /// The output of the graph of `window`, once `present` opened it.
    fn graph_of(&self, window: WindowId) -> Option<RenderOutputId> {
        let state = self.world.resource::<PresentState>().ok()?;
        let outputs = state.shared.outputs();
        outputs
            .iter()
            .find(|record| record.window == window)
            .and_then(|record| record.graph)
    }

    /// What the graph of rendering says of the output of `window`, open.
    #[track_caller]
    fn graph_facts(&mut self, window: WindowId) -> OutputFacts {
        self.graph_of(window)
            .and_then(|id| self.with_graphs(|graphs| graphs.output_facts(id)))
            .unwrap_or_else(|| panic!("an output of the graph"))
    }

    /// The image of the form the graph of rendering made last for `window`.
    #[track_caller]
    fn form_of(&mut self, window: WindowId) -> Arc<OutputImage> {
        self.graph_of(window)
            .and_then(|id| self.with_graphs(|graphs| graphs.image(id)))
            .unwrap_or_else(|| panic!("a form of the output"))
    }

    /// What `present.output.list` says of `window`.
    #[track_caller]
    fn listed(&self, window: WindowId) -> crate::commands::OutputEntry {
        self.world
            .resource::<PresentState>()
            .ok()
            .and_then(|state| {
                state
                    .outputs()
                    .outputs
                    .into_iter()
                    .find(|entry| WindowId::parse(&entry.window).is_ok_and(|id| id == window))
            })
            .unwrap_or_else(|| panic!("an output listed"))
    }

    /// Waits until the form of `window` drew: said `in_force` by `present.output.list`.
    fn proved(&mut self, window: WindowId) -> bool {
        self.until(|bench| bench.listed(window).graph_state.as_deref() == Some("in_force"))
    }

    /// Deposits on the output of `window`, open, the passes of another module that do `work`, as
    /// that module does at its point of service.
    #[track_caller]
    fn deposit_other(&mut self, window: WindowId, work: &Arc<OtherWork>) {
        let texture = self
            .shown_in(crate::test_support::SDR_FORMAT)
            .unwrap_or_else(|| panic!("a texture"));
        let source = work.copies.map(|copied| self.copied(copied));
        let set = other_contribution(texture, source, work);
        let id = self
            .graph_of(window)
            .unwrap_or_else(|| panic!("an output of the graph"));
        let taken = self.with_graphs(|graphs| graphs.sink().deposit(id, set).is_ok());
        assert!(taken, "the contribution deposited");
    }

    /// The texture the pass of another module copies from, destroyed already when `copied` says so.
    fn copied(&self, copied: Copied) -> t3dd_gpu::TextureId {
        let device = self.strong_device();
        let source = device
            .create_texture(
                &test_texture_desc_in(SIZE, crate::test_support::SDR_FORMAT),
                None,
            )
            .unwrap_or_else(|error| panic!("the texture copied: {error}"));
        if copied == Copied::Gone {
            device
                .destroy(t3dd_gpu::DeviceObject::Texture(source))
                .unwrap_or_else(|error| panic!("the texture destroyed: {error}"));
        }
        source
    }

    /// Opens a window whose first form fails at each opening of its output, `arm` called as each
    /// output opens, before its first image: what `present.output.list` says of it once it stays
    /// failed, after each failure was said, and the images it presented.
    #[track_caller]
    fn fails_from_its_first_form(
        &mut self,
        arm: impl Fn(&mut Self, WindowId),
    ) -> (crate::commands::OutputEntry, u64) {
        let mut listener = self.listen(&["present.output_failed"]);
        let window = self
            .client
            .request_create(&window_spec())
            .unwrap_or_else(|error| panic!("a window: {error}"));
        let mut armed = None;
        let mut heard = Vec::new();
        let failed = self.until(|bench| {
            // As a module that follows the outputs, before the point of service that compiles the
            // first form of the output opened.
            let opened = bench.graph_of(window);
            if opened.is_some() && opened != armed {
                arm(bench, window);
                armed = opened;
            }
            heard.extend(bench.heard(&mut listener));
            heard
                .iter()
                .any(|(_, words)| of_window(window, words) && words[5] == 0)
        });
        assert!(failed, "failed past its bound: {heard:?} {}", self.status());
        let bound = crate::settings::PresentOutputSettings::default().max_restarts;
        assert_eq!(
            heard.len(),
            usize::try_from(bound + 1).unwrap_or(usize::MAX),
            "each failure said, not one more: {heard:?}"
        );
        let presented = OutputCounters::read(&self.shared_of(window).counters.presented);
        let listed = self.listed(window);
        assert_eq!(listed.state, "failed");
        (listed, presented)
    }

    /// Writes `texels` into `texture`, of the size of the windows of the tests: from a thread that
    /// is none of the image, as the card asks of a background submission.
    fn send_texels(
        &mut self,
        texture: t3dd_gpu::TextureId,
        format: t3dd_gpu::TextureFormat,
        texels: &[u8],
    ) {
        let device = self.strong_device();
        // A region of the upload ring opens at a point of service.
        let sent = self.until(|_| {
            thread::scope(|scope| {
                scope
                    .spawn(|| texels_sent(&device, texture, format, texels))
                    .join()
                    .unwrap_or_else(|_| panic!("the texels sent"))
            })
        });
        assert!(sent, "a region of the upload ring");
    }

    /// The bytes of `texture` on the reference device.
    fn texels_of(&self, texture: t3dd_gpu::TextureId) -> Vec<u8> {
        let device = self.strong_device();
        let word = HandleWord {
            kind: HandleKind::Texture,
            index: texture.raw().index(),
            generation: texture.raw().generation().get(),
        };
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            panic!("a live texture");
        };
        let mut read = Vec::new();
        assert!(
            Self::reference(&device).read_content(slot, &mut |bytes| read = bytes.to_vec()),
            "its content read"
        );
        read
    }

    /// The image shown in the format of `shared`, its output, filled with a pattern no other
    /// texture holds: the bytes it holds.
    fn show_a_pattern(&mut self, shared: &OutputShared) -> Vec<u8> {
        let format = shared
            .output_format()
            .unwrap_or_else(|| panic!("the format of the output"));
        let shown = self
            .shown_in(format)
            .unwrap_or_else(|| panic!("the image shown"));
        let pattern = pattern_in(format);
        self.send_texels(shown, format, &pattern);
        pattern
    }

    /// Fails unless the output of `shared` holds `pattern`, byte for byte.
    #[track_caller]
    fn assert_output_holds(&self, shared: &OutputShared, pattern: &[u8]) {
        let (output, size) = shared
            .output()
            .unwrap_or_else(|| panic!("the output of the window"));
        assert_eq!(size, SIZE);
        assert!(self.texels_of(output) == pattern, "the image shown in it");
    }

    /// Switches `present` by `sense`, then serves until it took effect.
    fn switch_present(&mut self, sense: SwitchSense, state: ModuleState) {
        let _ = self
            .host
            .board()
            .request(
                crate::MODULE_NAME.0,
                Switch {
                    sense,
                    admin: true,
                    invocation: 0,
                },
            )
            .unwrap_or_else(|error| panic!("the switch: {error}"));
        assert!(
            self.until(|bench| bench.host.board().state_of(crate::MODULE_NAME.0) == Some(state)),
            "present switched"
        );
    }
}

/// Writes `texels` into `texture`, of the size of the windows of the tests, on `device`: `false`
/// while no region of the upload ring is open.
fn texels_sent(
    device: &GpuDevice,
    texture: t3dd_gpu::TextureId,
    format: t3dd_gpu::TextureFormat,
    texels: &[u8],
) -> bool {
    let Ok(mut leased) = device.begin_background_region() else {
        return false;
    };
    let mut pass = device
        .begin_copy(&PassHeader::main(1, leased.pass_region()))
        .unwrap_or_else(|error| panic!("a pass: {error}"));
    pass.upload_texels(texels, texture, SIZE, format)
        .unwrap_or_else(|error| panic!("the texels: {error}"));
    let tape = pass
        .finish()
        .unwrap_or_else(|error| panic!("the tape: {error}"));
    let sent = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased));
    assert!(
        matches!(sent, Ok(BackgroundSubmit::Submitted(_))),
        "the texels sent"
    );
    true
}

/// What the pass of another module does, as a test asks.
#[derive(Default)]
struct OtherWork {
    /// The recordings that fail from now on; `ALL_FAIL`, every one.
    faults: AtomicU32,
    /// The stamp of the pass: another one records it again.
    stamp: AtomicU64,
    /// The output published again as each recording fails, as by its thread of presentation: the
    /// pass then draws into it, and fails for a texture gone.
    replaces: Option<Arc<OutputShared>>,
    /// The copy it records, one the card skips.
    copies: Option<Copied>,
    /// Whether the image carries a block of constants, which takes a place in the upload ring.
    block: bool,
    /// Called at each recording with the region the image claimed; given, the pass records at every
    /// image.
    recorded: Option<Box<dyn Fn(u32) + Send + Sync>>,
}

impl OtherWork {
    /// The work whose next `faults` recordings fail.
    fn failing(faults: u32) -> Self {
        Self {
            faults: AtomicU32::new(faults),
            ..Self::default()
        }
    }
}

/// A copy the card skips.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Copied {
    /// Past the edge of its textures: recorded wrong.
    PastTheEdge,
    /// From a texture destroyed.
    Gone,
}

/// The pass of another module.
struct OtherPass {
    work: Arc<OtherWork>,
    /// What it copies from and into, when it copies.
    copy: Option<[UseToken; 2]>,
}

impl PassRecord for OtherPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        if self.work.recorded.is_some() {
            return Stamp::ALWAYS;
        }
        Stamp(self.work.stamp.load(Ordering::Acquire))
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let work = &self.work;
        if let Some(recorded) = &work.recorded {
            recorded(ctx.facts().region());
        }
        if let Some([Some(from), Some(into)]) =
            self.copy.map(|copy| copy.map(|token| ctx.current(token)))
        {
            let times = if work.copies == Some(Copied::PastTheEdge) {
                2
            } else {
                1
            };
            ctx.recorder().copy_texture(&TextureCopy::TextureToTexture {
                from: TextureRegion::corner(from.texture),
                to: TextureRegion::corner(into.texture),
                extent: SIZE.map(|side| side * times),
            });
        }
        let left = work.faults.load(Ordering::Acquire);
        if left == 0 {
            return Ok(());
        }
        if left != ALL_FAIL {
            work.faults.store(left - 1, Ordering::Release);
        }
        let code = match &work.replaces {
            Some(shared) => {
                let cell = shared.output_cell();
                cell.publish(cell.read());
                t3dd_gpu::codes::STALE_HANDLE
            }
            None => t3dd_render_graph::codes::UNKNOWN_RESOURCE,
        };
        Err(RecordFault { code })
    }
}

/// The contribution of another module: one pass that does `work`, into `texture` or into the output
/// of the window it replaces, copying from `source` when it copies. The textures of the tests are
/// just made, laid out by no one: their first image enters them without content.
#[track_caller]
fn other_contribution(
    texture: t3dd_gpu::TextureId,
    source: Option<t3dd_gpu::TextureId>,
    work: &Arc<OtherWork>,
) -> PassSet {
    let cell_of = |texture| {
        let cell = TextureCell::new(FirstEntry::WithoutContent);
        cell.publish(Some(CurrentTexture {
            texture,
            extent: SIZE,
            format: crate::test_support::SDR_FORMAT,
        }));
        cell
    };
    let cell = work
        .replaces
        .as_ref()
        .map_or_else(|| cell_of(texture), |shared| shared.output_cell().clone());
    let mut builder = PassSetBuilder::new(OTHER_CONTRIBUTION, 1);
    let target = builder.import_texture(
        name_key("test_target"),
        ImportedTexture::Current(cell),
        Use::CopySource,
        Use::CopySource,
    );
    if work.block {
        let _ = builder.image_block(name_key("test_block"), 64);
    }
    let source = source.map(|source| {
        builder.import_texture(
            name_key("test_source"),
            ImportedTexture::Current(cell_of(source)),
            Use::CopySource,
            Use::CopySource,
        )
    });
    let mut pass = builder.pass(name_key(OTHER_PASS));
    let copy = source.map(|source| pass.copy_from(DeclaredResource::Texture(source)).token());
    let into = pass.copy_to(DeclaredResource::Texture(target)).token();
    pass.record(Box::new(OtherPass {
        work: Arc::clone(work),
        copy: copy.map(|from| [from, into]),
    }));
    builder
        .finish()
        .unwrap_or_else(|error| panic!("the contribution: {error}"))
}

/// Whether `words`, those of an event of `present`, are of `window`.
fn of_window(window: WindowId, words: &t3dd_command::EventPayload) -> bool {
    let raw = window.raw();
    words[0] == u64::from(raw.index()) && words[1] == u64::from(raw.generation().get())
}

impl Drop for Bench {
    fn drop(&mut self) {
        if thread::panicking() {
            return;
        }
        self.host.stop_all(
            &mut ServiceContext {
                track: TrackId::MAIN,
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
        bench.stage_added(window).is_some(),
        "the stage added: {:?} {} {:?}",
        bench.host.board().state_of(crate::MODULE_NAME.0),
        bench.status(),
        bench.host.board().state_of(t3dd_gpu::MODULE_NAME.0)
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
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || shared
            .in_flight
            .waiting()
            == 0),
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

/// The plan of the image of each output claims its cases before a pass records (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10),
/// and the outputs of one device share one count: their images take turns, and each takes the region
/// after that of the image before it, whichever output it is of. Two outputs may well start in the
/// same region, a whole turn apart (request 310): what never happens is two images in a row there.
/// Faults posed, each seen failing: the claim taken out (every image in the region 0); a counter of
/// the images output by output (an image after one of the other output takes its region, or skips
/// one).
#[test]
fn the_outputs_of_one_device_claim_their_regions_in_turn() {
    let mut bench = Bench::new(true);
    let windows = [bench.window(), bench.window()];
    // The images of the device in the order they are recorded, one out at a time: the window of
    // each, the region it claimed.
    let images: Arc<Mutex<Vec<(WindowId, u32)>>> = Arc::default();
    for window in windows {
        assert!(bench.presented(window, 1), "{}", bench.status());
        let before = bench.form_of(window).number();
        let log = Arc::clone(&images);
        let work = OtherWork {
            recorded: Some(Box::new(move |region| log.locked().push((window, region)))),
            ..OtherWork::default()
        };
        bench.deposit_other(window, &Arc::new(work));
        assert!(
            bench.until(|bench| bench.form_of(window).number() != before
                && bench.graph_facts(window).trial == TrialState::Proved),
            "the form that notes its regions in force: {}",
            bench.status()
        );
    }
    let regions = bench.strong_device().upload_ring().regions();
    assert!(regions > 1, "the device has {regions} regions");
    // From here on, every image of the device is noted.
    let from = images.locked().len();
    let turns = usize::try_from(regions).unwrap_or(usize::MAX) * 2;
    let met = bench.until(|_| {
        let images = images.locked();
        let noted = images.get(from..).unwrap_or_default();
        let changes = noted.windows(2).filter(|pair| pair[0].0 != pair[1].0);
        changes.count() >= turns
    });
    assert!(met, "the images take turns: {}", bench.status());
    let images = images.locked();
    let noted = images.get(from..).unwrap_or_default();
    assert!(
        noted
            .windows(2)
            .all(|pair| pair[1].1 == (pair[0].1 + 1) % regions),
        "each image takes the region after that of the image before, of {regions}: {noted:?}"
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
    let shared = bench.shared_of(window);
    assert!(
        bench.presents_more(window, &shared, 1),
        "the output goes on"
    );
}

/// `a_lost_list_closes_and_opens_the_output_once`: a list of the tapes lost after a fault of a
/// node: the image lost `ImageAborted`, counted once in `tapes_lost`, the output of the graph
/// closed and opened again once at the next point of service, and the images after it presented.
/// Fault seen failing: how the image ended read from the case of the tapes of a form gone (the loss
/// never seen, every image after it lost).
#[test]
fn a_lost_list_closes_and_opens_the_output_once() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let first = bench.graph_of(window);
    let stage = shared.stage.load(Ordering::Relaxed);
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
    let again = bench.presents_more(window, &shared, IMAGES);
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
    let again = bench.graph_of(window);
    assert!(again.is_some() && again != first, "opened again");
    assert_eq!(
        shared.stage.load(Ordering::Relaxed),
        stage + 1,
        "its images are those of another stage"
    );
    assert!(
        bench.until(|_| shared.was_presented(shared.image.load(Ordering::Relaxed))),
        "known under the new one"
    );
    assert!(bench.proved(window), "{}", bench.status());
    assert_eq!(bench.graph_facts(window).compiled, 1, "once");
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
    let shared = bench.present_shared();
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

/// `a_device_gone_closes_the_outputs_and_the_next_opens_them` (P1.7): the device of the module `gpu`
/// gone, the stage of the window goes and its output of the graph is closed, the window kept; a
/// device there again, another output of the graph is opened on it, whose form draws. Fault seen
/// failing: the change of device not followed (the stage and the output of the device gone kept).
#[test]
fn a_device_gone_closes_the_outputs_and_the_next_opens_them() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let first = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    bench.find_device(DeviceFound::Gone);
    assert!(
        bench.until(|bench| !bench.has_stage(window) && bench.graph_of(window).is_none()),
        "the stage and the output of the graph let go: {}",
        bench.status()
    );
    let held = bench.with_graphs(|graphs| graphs.output_facts(first));
    assert!(held.is_none(), "the output of the graph closed");
    assert!(
        bench.client.window(window).is_ok_and(|view| view.created),
        "the window kept"
    );
    bench.find_device(DeviceFound::OfTheModule);
    assert!(bench.proved(window), "drawn again: {}", bench.status());
    let again = bench.graph_of(window);
    assert!(again.is_some() && again != Some(first), "opened again");
    let shared = bench.shared_of(window);
    assert!(bench.presents_more(window, &shared, 1), "presented again");
}

/// `a_device_replaced_takes_the_outputs_to_the_next` (P1.7): another device in place of the one of
/// the module `gpu`, none missing between them: the output of the graph on the first is closed,
/// another is opened on the second, whose images are presented; then back on the first, nothing of
/// `present` nor of its graph keeps the second. Fault seen failing: a device taken for the one
/// before as long as there is one (the window stays on the first).
#[test]
fn a_device_replaced_takes_the_outputs_to_the_next() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    let first = bench.device();
    assert!(
        bench.until(|bench| bench.drawn_on(window, &first, None)),
        "drawn on the first: {}",
        bench.status()
    );
    let on_first = bench.graph_of(window);
    let other = open_reference().unwrap_or_else(|error| panic!("another device: {error}"));
    let other = Arc::new(other);
    other
        .start_watch_on(&bench.scheduler)
        .unwrap_or_else(|error| panic!("its watcher: {error}"));
    let second = Arc::downgrade(&other);
    bench.find_device(DeviceFound::Replaced(Weak::clone(&second)));
    assert!(
        bench.until(|bench| {
            // No module serves this device: its owner does.
            let _ = service_point(&other).unwrap_or_else(|error| panic!("its service: {error}"));
            bench.drawn_on(window, &second, on_first)
        }),
        "drawn on the second: {}",
        bench.status()
    );
    let closed = on_first.is_some_and(|id| {
        bench
            .with_graphs(|graphs| graphs.output_facts(id))
            .is_none()
    });
    assert!(closed, "the output of the graph on the first closed");
    let on_second = bench.graph_of(window);
    bench.find_device(DeviceFound::OfTheModule);
    assert!(
        bench.until(|bench| bench.drawn_on(window, &first, on_second)),
        "drawn on the first again: {}",
        bench.status()
    );
    drop(other);
    assert!(
        bench.until(|_| second.strong_count() == 0),
        "the second let go"
    );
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

/// A new value of `present.layer_images` waits for the surfaces (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// the thread makes its surface again with the images asked at a turn
/// without an image waiting, which may come while the card still holds an image in flight (the
/// rule looks at the image waiting only);
/// only once the surface is made again does the module say the surfaces reloaded, the value
/// running from the next lot. At each lot, the card held or free: the value that runs runs on a
/// surface of two images; the value that waits waits on a surface of three or two. The value
/// runs in the end. Fault seen failing: the module that says the surfaces reloaded as soon as it
/// learns the value (it runs on the surface made with three).
#[test]
fn a_new_layer_images_is_said_in_force_once_the_surfaces_are_made_again() {
    let two = t3dd_settings::SettingType::to_value(&crate::settings::LayerImagesChoice::Two);
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let before = bench.made_images(window);
    assert_eq!(before, 3, "auto: two images in flight at most, plus one");
    let shared = bench.shared_of(window);
    bench.hold_the_card(true);
    assert!(
        bench.presents_more(window, &shared, 1),
        "an image in flight on the card held"
    );
    let running_before = bench.running(PresentBaseSettings::LAYER_IMAGES_NAME);
    let mut at = 1;
    let report = bench.settings_lot(
        at,
        Some((PresentBaseSettings::LAYER_IMAGES_NAME, two.clone())),
    );
    assert_eq!(report.waits_told, 1, "{report:?}");
    assert_ne!(running_before.as_ref(), Some(&two), "the value waits");
    for _ in 0..HELD_CYCLES {
        at += 1;
        bench.settings_lot(at, None);
        bench.show_everywhere();
        bench.ask_images();
        bench.cycle();
        bench.client.wake_loop();
        let made = bench.made_images(window);
        if bench
            .running(PresentBaseSettings::LAYER_IMAGES_NAME)
            .as_ref()
            == Some(&two)
        {
            assert_eq!(made, 2, "lot {at}: the value runs on a surface of two");
        } else {
            assert_eq!(
                bench.running(PresentBaseSettings::LAYER_IMAGES_NAME),
                running_before,
                "lot {at}: still waits"
            );
            assert!(
                made == before || made == 2,
                "lot {at}: the value waits on a surface of three or two, not {made}"
            );
        }
    }
    bench.hold_the_card(false);
    let mut held_other = None;
    let ran = bench.lots_until_running(
        &mut at,
        PresentBaseSettings::LAYER_IMAGES_NAME,
        &two,
        &mut |bench, runs| {
            let made = bench.made_images(window);
            if runs && made != 2 {
                held_other = Some(made);
            }
        },
    );
    assert!(
        ran,
        "the value runs once the surface is made again: {}",
        bench.status()
    );
    assert_eq!(
        held_other, None,
        "the value ran on a surface of other images"
    );
    assert_eq!(bench.made_images(window), 2);
    assert!(
        bench.presents_more(window, &shared, 1),
        "the output presents on its new surface"
    );
}

impl Bench {
    /// Plays lots of service after the lot `at`, each with a cycle of the conductor and an image
    /// asked, until the setting `name` runs at `value`, at most `TEST_WAIT_LIMIT`; at each lot, `check`
    /// reads the bench while the value waits (`false`) and once it runs (`true`).
    fn lots_until_running(
        &mut self,
        at: &mut u64,
        name: &str,
        value: &SettingValue,
        check: &mut dyn FnMut(&Self, bool),
    ) -> bool {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            *at += 1;
            self.settings_lot(*at, None);
            let runs = self.running(name).as_ref() == Some(value);
            check(self, runs);
            if runs {
                return true;
            }
            self.show_everywhere();
            self.ask_images();
            self.cycle();
            self.client.wake_loop();
            false
        })
    }

    /// The class the list of the threads says asked for the thread of presentation of the
    /// output of rank 0.
    fn present_thread_class(&self) -> Option<t3dd_topology::ThreadClass> {
        self.scheduler
            .thread_list()
            .into_iter()
            .find(|record| record.name == first_present_thread())
            .map(|record| record.requested)
    }

    /// The shared state of the module `present` installed in the world.
    fn present_shared(&self) -> Arc<crate::module::PresentShared> {
        crate::module::present_outputs(&self.world).unwrap_or_else(|| panic!("present installed"))
    }
}

/// The name of the first thread of presentation in the list of the threads: its name, then its
/// index.
fn first_present_thread() -> String {
    format!("{}-0", crate::module::THREAD_NAME)
}

/// Fixed (test): the cadence of the faster display of the tests of the period.
const FASTER_HZ: u32 = 120;

/// The handoff outlives a life of the module: a second life poses its own class of the threads
/// there as it is prepared, never the one a life before left, and its threads hold it. Fault
/// seen failing: the class posed only at a change of the setting (the second life's thread poses
/// on itself the class the life before left).
#[test]
fn a_second_life_holds_its_own_class_not_the_one_left() {
    let declared = PresentBaseSettings::default().thread_class;
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let handoff = Arc::clone(&bench.present_shared().handoff);
    // What a life before, at another class, leaves in the handoff.
    handoff.set_thread_class(crate::settings::class_rank(
        t3dd_tasks::DedicatedClass::Idle,
    ));
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    bench.switch_present(SwitchSense::On, ModuleState::On);
    assert_eq!(
        handoff.thread_class_rank(),
        crate::settings::class_rank(declared),
        "the class of the second life"
    );
    assert!(bench.presented(window, 2), "the second life presents");
    // The thread of the life before out of the list, so that the line read is the new thread's.
    assert!(
        bench.until(|bench| bench
            .scheduler
            .thread_list()
            .iter()
            .filter(|record| record.name == first_present_thread())
            .count()
            == 1),
        "the thread of the first life gone from the list"
    );
    assert_eq!(
        bench.present_thread_class(),
        Some(declared.class()),
        "its thread holds its class"
    );
}

/// The handoff outlives a life of the module: a second life poses there, as it is prepared,
/// whether a value of `present.layer_images` waits for the surfaces, never the wait a life
/// before left, so that its threads do not ask its service at each surface made for a value
/// nobody waits for. Fault seen failing: the wait posed only at a change of the setting (left
/// true by the life before).
#[test]
fn a_second_life_clears_the_wait_of_the_surfaces_left() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let handoff = Arc::clone(&bench.present_shared().handoff);
    // What a life before, a value of the layer waiting, leaves in the handoff.
    handoff.set_layer_awaited(true);
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    bench.switch_present(SwitchSense::On, ModuleState::On);
    assert!(
        !handoff.layer_awaited(),
        "no value waits in the second life"
    );
}

/// A list of the displays read while the main thread writes it poses no period:
/// the reader is given the list before, or none, and an empty list would give the
/// window the cadence of fallback; every period stays as it was and the module asks its service
/// again, the next point of service reading the list whole. The list is read only when it changed:
/// the displays change (a scale) while the writes are held. Fault seen failing:
/// the periods posed from the list the stale read gave (none here: the window of a display at
/// 120 Hz at the 60 Hz of fallback, and the module not served again).
#[test]
fn a_stale_list_of_the_displays_poses_no_period() {
    let mut bench = Bench::of(&Setup {
        cadence: Some(Rate::whole(FASTER_HZ)),
        ..Setup::new(true)
    });
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    assert_eq!(
        shared.period(),
        period_at(FASTER_HZ),
        "at its display's cadence"
    );
    let module = bench.present_shared();
    // The modules served at rest, `present` not asking: the least of a few points of service.
    let at_rest = (0..HELD_LOTS)
        .map(|_| bench.serve().served)
        .min()
        .unwrap_or_default();
    // The displays read whole before the writes are held.
    let mut displays = Vec::new();
    assert!(!bench.client.displays().read(&mut displays), "read whole");
    t3dd_platform::conformance::hold_display_writes(&bench.client, true);
    let scaled: Vec<_> = displays
        .iter()
        .map(|display| t3dd_platform::DisplayInfo {
            scale: display.scale * 2.0,
            ..*display
        })
        .collect();
    let version = bench.client.displays().version();
    bench
        .events
        .send(OwnedEvent::Displays(scaled))
        .unwrap_or_else(|error| panic!("the displays said: {error}"));
    bench.client.wake_loop();
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || bench
            .client
            .displays()
            .version()
            != version),
        "the displays written"
    );
    module.ask_service_for_tests();
    let _ = bench.serve();
    assert_eq!(shared.period(), period_at(FASTER_HZ), "no period posed");
    assert_eq!(
        bench.serve().served,
        at_rest + 1,
        "the module asked its service again itself"
    );
    t3dd_platform::conformance::hold_display_writes(&bench.client, false);
    let _ = bench.serve();
    assert_eq!(shared.period(), period_at(FASTER_HZ), "read whole again");
}

/// The period of an output follows the cadence of the display of its window:
/// the person changes the cadence of the display, the window staying on
/// it; the loop reads the displays on the notice of the system, tells the line of `present`
/// (`SurfaceLine::displays_changed`), which asks the service of the module, whose point of
/// service sees the version of the list move and poses the period of the new cadence, the same
/// stage presenting on, no image lost. The test asks no service itself. Faults seen failing: the
/// version left out of what the period is posed with (the period of the cadence before, for
/// ever); the line that asks no service at the notice.
#[test]
fn the_period_follows_the_cadence_of_the_display() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let stage = bench.stage_added(window);
    assert!(stage.is_some(), "the stage of the output added");
    assert_eq!(shared.period(), period(), "at the cadence of its display");
    let faster = t3dd_platform::DisplayInfo {
        nominal: Some(Rate::whole(FASTER_HZ)),
        ..one_display()
    };
    bench
        .events
        .send(OwnedEvent::Displays(vec![faster]))
        .unwrap_or_else(|error| panic!("the displays said: {error}"));
    assert!(
        bench.until(|_| shared.period() == period_at(FASTER_HZ)),
        "the period of the new cadence: {:?}",
        shared.period()
    );
    bench.assert_presents_on(window, &shared, stage);
}

/// Fixed (test): a cadence whose images of `render_graph.stats.history_ms` pass
/// `render_graph.stats.history_images`, at their defaults.
const RING_HZ: u32 = 240;

/// `the_period_of_the_display_sizes_the_ring_of_the_times` (P1.7, R5.8): the display of the window
/// takes a faster cadence; `present` says its period to the graph of rendering, whose ring of the
/// times covers `render_graph.stats.history_ms` at it, nothing compiled and the same stage. Fault
/// seen failing: the period never given to the graph (the ring at its least for ever).
#[test]
fn the_period_of_the_display_sizes_the_ring_of_the_times() {
    let stats = t3dd_render_graph::settings::RenderGraphStatsSettings::default();
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let stage = bench.stage_added(window);
    let posted = bench.graph_facts(window).compilations_posted;
    assert_eq!(
        timing_images(&bench.form_of(window)),
        stats.history_images,
        "the least, at the cadence of the tests"
    );
    let faster = t3dd_platform::DisplayInfo {
        nominal: Some(Rate::whole(RING_HZ)),
        ..one_display()
    };
    bench
        .events
        .send(OwnedEvent::Displays(vec![faster]))
        .unwrap_or_else(|error| panic!("the displays said: {error}"));
    let history = NanoDuration::from_millis(u64::from(stats.history_ms)).0;
    let images = u32::try_from(history.div_ceil(period_at(RING_HZ).0)).unwrap_or(u32::MAX);
    assert!(images > stats.history_images, "past the least");
    assert!(
        bench.until(|bench| timing_images(&bench.form_of(window)) == images),
        "a ring of {images} images: {}",
        timing_images(&bench.form_of(window))
    );
    assert_eq!(
        bench.graph_facts(window).compilations_posted,
        posted,
        "nothing compiled"
    );
    let shared = bench.shared_of(window);
    bench.assert_presents_on(window, &shared, stage);
}

/// A point of service while the displays do not change reads no list of the displays: one load of
/// its version. Fault seen failing: the list read at each point of service.
#[test]
fn a_service_without_a_change_of_the_displays_reads_no_list() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let module = bench.present_shared();
    let reads = module
        .display_reads
        .load(core::sync::atomic::Ordering::Relaxed);
    for _ in 0..HELD_LOTS {
        module.ask_service_for_tests();
        let _ = bench.serve();
    }
    assert_eq!(
        module
            .display_reads
            .load(core::sync::atomic::Ordering::Relaxed),
        reads,
        "no list read"
    );
}

/// A window the system gives another display takes its cadence: the
/// notice of the display changed asks the service of the module, whose point of service poses
/// the period of the new display; the test asks no service itself. Fault seen failing: the line
/// that asks no service at the notice (the cadence before, until another cause serves the
/// module).
#[test]
fn a_window_on_another_display_takes_its_cadence() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    assert_eq!(shared.period(), period(), "at the cadence of its display");
    let first = t3dd_platform::DisplayInfo {
        nominal: Some(Rate::whole(HZ)),
        ..one_display()
    };
    let width = i32::try_from(first.size_px[0]).unwrap_or(i32::MAX);
    let second = t3dd_platform::DisplayInfo {
        key: t3dd_base::DisplayKey(first.key.0 + 1),
        position_px: [width, 0],
        nominal: Some(Rate::whole(FASTER_HZ)),
        ..first
    };
    bench
        .events
        .send(OwnedEvent::Displays(vec![first, second]))
        .unwrap_or_else(|error| panic!("the displays said: {error}"));
    bench
        .client
        .request_changes(
            window,
            &[t3dd_platform::WindowChange::Position([
                width.saturating_add(10),
                10,
            ])],
        )
        .unwrap_or_else(|error| panic!("the window moved: {error}"));
    assert!(
        bench.until(|bench| {
            // The displays read again, as a system that says a window moved does: the display
            // of the window noted, and the notice given to the line.
            let _ = bench.client.request_display_reread();
            shared.period() == period_at(FASTER_HZ)
        }),
        "the period of the display the window is on now: {:?}",
        shared.period()
    );
}

/// A new value of `present.thread_class` waits for the threads of presentation:
/// each poses the class on itself at a turn without an image waiting, its surface, its output and
/// its stage kept, and only once every thread holds it does the module say the threads reloaded,
/// the value running from the next lot. An image held waiting, the thread poses nothing: lots
/// after, the value still waits and the list of the threads says the class before; the image let
/// go, the thread poses the class, and at the lot the value runs the list says it; the same
/// output presents on, no surface made again, no image lost. Faults seen failing: the module that
/// never says the threads reloaded (the value waits for ever, the code before); the module that
/// says them reloaded without looking at the threads (the value runs while the image waits, three
/// times out of three).
#[test]
fn a_new_thread_class_is_said_in_force_once_the_threads_pose_it() {
    let economy = t3dd_tasks::DedicatedClass::Economy;
    let value = SettingValue::Choice(crate::settings::class_rank(economy));
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let made = bench.made_images(window);
    let surfaces = bench.status_now(window).surfaces_made;
    assert_eq!(
        bench.present_thread_class(),
        Some(PresentBaseSettings::default().thread_class.class()),
        "opened at the declared class"
    );
    // An image waiting, which the thread never sees: no turn of it is a safe point.
    shared.in_flight.notice_pushed();
    let report = bench.settings_lot(
        1,
        Some((PresentBaseSettings::THREAD_CLASS_NAME, value.clone())),
    );
    assert_eq!(report.waits_told, 1, "{report:?}");
    let mut at = 1;
    for _ in 0..HELD_LOTS {
        at += 1;
        bench.settings_lot(at, None);
        bench.cycle();
        bench.client.wake_loop();
        thread::sleep(HELD_STEP_GAP);
    }
    assert_ne!(
        bench
            .running(PresentBaseSettings::THREAD_CLASS_NAME)
            .as_ref(),
        Some(&value),
        "the value waits while an image waits"
    );
    assert_ne!(
        bench.present_thread_class(),
        Some(economy.class()),
        "no class posed while an image waits"
    );
    // The image let go: the next turn of the thread is a safe point.
    shared.in_flight.notice_handled(None);
    shared.wake();
    let mut ran_unposed = None;
    let ran = bench.lots_until_running(
        &mut at,
        PresentBaseSettings::THREAD_CLASS_NAME,
        &value,
        &mut |bench, runs| {
            if runs && bench.present_thread_class() != Some(economy.class()) {
                ran_unposed = bench.present_thread_class();
            }
        },
    );
    assert!(
        ran,
        "the value runs once the threads hold it: {}",
        bench.status()
    );
    assert_eq!(
        ran_unposed, None,
        "the value ran before the thread posed it"
    );
    assert!(
        Arc::ptr_eq(&shared, &bench.shared_of(window)),
        "the same output: its thread never started again"
    );
    assert_eq!(bench.made_images(window), made);
    assert_eq!(
        bench.status_now(window).surfaces_made,
        surfaces,
        "no surface made again"
    );
    bench.assert_presents_without_loss(window, &shared);
}

/// A new value of `present.fallback_refresh_hz` waits for the periods of the outputs:
/// at the next point of service the module poses the period of each output whose display
/// says no cadence anew, read by its stage at its next refresh and by its thread at its next
/// acquisition, and says the module reloaded; the value runs from the next lot, the period of the
/// output already at the new cadence; the same stage presents on, no image lost. Faults seen
/// failing: the module that never says itself reloaded (the value waits for ever, the code
/// before); the module said reloaded with the period of the stage left as it was added.
#[test]
fn a_new_fallback_refresh_hz_is_said_in_force_once_the_periods_are_posed() {
    const SLOWER_HZ: u32 = 30;
    let value = SettingValue::Unsigned(u64::from(SLOWER_HZ));
    let mut bench = Bench::of(&Setup {
        cadence: None,
        ..Setup::new(true)
    });
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let stage = bench.stage_added(window);
    assert!(stage.is_some(), "the stage of the output added");
    assert_eq!(
        shared.period(),
        period_at(PresentBaseSettings::default().fallback_refresh_hz),
        "at the declared fallback"
    );
    let report = bench.settings_lot(
        1,
        Some((PresentBaseSettings::FALLBACK_REFRESH_HZ_NAME, value.clone())),
    );
    assert_eq!(report.waits_told, 1, "{report:?}");
    assert_ne!(
        bench
            .running(PresentBaseSettings::FALLBACK_REFRESH_HZ_NAME)
            .as_ref(),
        Some(&value),
        "the value waits"
    );
    let mut ran_at = None;
    let ran = bench.lots_until_running(
        &mut 1,
        PresentBaseSettings::FALLBACK_REFRESH_HZ_NAME,
        &value,
        &mut |_, runs| {
            if runs {
                ran_at = Some(shared.period());
            }
        },
    );
    assert!(
        ran,
        "the value runs once the periods are posed: {}",
        bench.status()
    );
    assert_eq!(
        ran_at,
        Some(period_at(SLOWER_HZ)),
        "the period posed before it ran"
    );
    bench.assert_presents_on(window, &shared, stage);
}

/// `no_wait_on_frame_threads_for_present` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12, D3): the card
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
    let stopped = bench.comes_to_rest(&shared, true);
    assert!(stopped, "the images launched stop at the bound");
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
    assert!(
        bench.presents_more(window, &shared, 1),
        "the output presents again once the card goes on"
    );
}

/// A window the loop writes as the module serves (a resize under way on the main thread) keeps
/// its output: the list says it skipped a window, so no output ends, no entry is forgotten, and
/// the service is asked again. Fault seen failing: the window absent from the list taken for gone,
/// its output ended and made anew (another shared state).
#[test]
fn a_window_written_by_the_loop_as_the_module_serves_keeps_its_output() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(
        bench.stage_added(window).is_some(),
        "the stage added: {}",
        bench.status()
    );
    let before = bench.shared_of(window);
    let shared = Arc::clone(
        &bench
            .world
            .resource::<PresentState>()
            .unwrap_or_else(|error| panic!("{error}"))
            .shared,
    );
    bench.client.hold_window_write_for_tests(window);
    shared.ask_service_for_tests();
    bench.serve();
    let kept = bench
        .output_of(window)
        .map(|(_, now)| Arc::ptr_eq(&now, &before));
    // The write ended before the verdict, so that a failure leaves the loop as it was.
    bench.client.hold_window_write_for_tests(window);
    assert_eq!(kept, Some(true), "the same output: {}", bench.status());
}

/// A window whose program draws in it by a surface of its own (a menu of the editor) takes no output,
/// no graph and no share of the images in flight, beside a window that presents. Fault posed: every
/// window of the list given an output.
#[test]
fn a_window_with_a_surface_of_its_program_takes_no_output() {
    let mut bench = Bench::new(true);
    let mut spec = window_spec();
    spec.placement.own_surface = true;
    let own = bench
        .client
        .request_create(&spec)
        .unwrap_or_else(|error| panic!("the window asked: {error}"));
    let presents = bench.window();
    assert!(
        bench.until(|bench| bench.has_stage(presents)),
        "the stage added: {}",
        bench.status()
    );
    let view = bench.client.window(own);
    assert!(view.is_ok_and(|view| view.created), "both are open");
    assert!(bench.output_of(own).is_none(), "{}", bench.status());
}

/// A window closed while the list skips another the loop is writing loses its output: each
/// output absent from the list reads its window alone, the one skipped kept, the one gone ended.
/// Fault seen failing: every output kept while a window is skipped (the output of the window
/// closed kept for as long as the other is written).
#[test]
fn a_window_closed_while_another_is_skipped_loses_its_output() {
    let mut bench = Bench::new(true);
    let kept = bench.window();
    let closed = bench.window();
    assert!(
        bench.until(|bench| [kept, closed].iter().all(|window| bench.has_stage(*window))),
        "the stages added: {}",
        bench.status()
    );
    let before = bench.shared_of(kept);
    bench.client.hold_window_write_for_tests(kept);
    bench
        .client
        .request_destroy(closed)
        .unwrap_or_else(|error| panic!("the window closed: {error}"));
    let gone = bench.until(|bench| bench.output_of(closed).is_none());
    let same = bench
        .output_of(kept)
        .map(|(_, now)| Arc::ptr_eq(&now, &before));
    // The write ended before the verdict, so that a failure leaves the loop as it was.
    bench.client.hold_window_write_for_tests(kept);
    assert!(
        gone,
        "the output of the window closed ended: {}",
        bench.status()
    );
    assert_eq!(same, Some(true), "the window skipped kept its output");
}

/// `resize_never_waits_for_gpu_idle` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §2, LAT-R12; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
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
    let device = bench.device();
    let mut firsts = Vec::new();
    for round in 0..FIRST_RESIZES {
        bench.hold_the_card(true);
        // One image presented that the card never reaches: in flight when the window is resized.
        assert!(
            bench.presents_more(window, &shared, 1),
            "an image in flight on the card held"
        );
        let to = if round % 2 == 0 { RESIZED_HELD } else { SIZE };
        firsts.push(bench.timed_resize(window, &shared, to));
        // The card held through the last round and the resizes after it.
        if round + 1 < FIRST_RESIZES {
            bench.hold_the_card(false);
        }
    }
    // The card held since the last image in flight: what it reached then.
    let completed = device
        .upgrade()
        .map(|device| device.completed(QueueRole::Main));
    // The first resize after an image in flight never reached, the least of `FIRST_RESIZES`:
    // bounded on its own, apart from the resizes after it.
    let period = bench.period_time();
    let first = firsts.iter().min().copied().unwrap_or_default();
    assert!(
        first < slowest_free + period,
        "the first resize took {first:?} at least the card held, {slowest_free:?} at most the card free"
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
    assert!(
        bench.presents_more(window, &shared, 1),
        "the output presents at its new size"
    );
}

/// `the_card_of_the_display_is_read_with_the_surface` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.8;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): as the surface of a window is made, the card of the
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
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            bench.client.wake_loop();
            windows
                .iter()
                .all(|id| bench.client.window(*id).is_ok_and(|view| view.created))
        }),
        "the windows open"
    );
    // The board answers at a cycle of the conductor alone: served without one, the first graph
    // ready takes its one place, the other is sent back.
    let shared = bench.present_shared();
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            bench.serve();
            shared.stage_requests_refused.load(Ordering::Relaxed) >= 1
        }),
        "the board sends one back: {}",
        bench.status()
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
/// presents on. The form of the graph, which drew the window in the format before, stays in force and
/// copies the image shown in the new format byte for byte (P1.7). Faults seen failing: the read that
/// never asks the system (nothing changes, no event); the configuration skipped (the output kept in
/// the format before: no image presented after, each copy refused).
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
    let form = bench.form_of(window).number();
    let mut listener = bench.listen(&["present.hdr_changed"]);
    bench.announce_rgba_only(true);
    assert!(
        bench.ask_of_output(
            PresentOutputRereadCommand::NAME,
            &format!("{{\"output\":\"{window}\"}}")
        ),
        "the read asked of a thread that runs"
    );
    // Waited for by what the test reads, never by the count of the change, written before the
    // output is made again and the change said.
    let raw = window.raw();
    let mut heard = Vec::new();
    let found = bench.until(|bench| {
        heard.extend(bench.heard(&mut listener));
        shared.output_format() == Some(t3dd_gpu::TextureFormat::Rgba8Unorm)
            && heard.iter().any(|(_, words)| {
                words[0] == u64::from(raw.index()) && words[1] == u64::from(raw.generation().get())
            })
    });
    assert!(
        found,
        "the output made again in the format carried, the change said for its window: {heard:?} {}",
        bench.status()
    );
    assert!(shared.capabilities().2 >= 1, "the change counted");
    let faulty = bench.faulty_commands();
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "presents on in the new format: {}",
        bench.status()
    );
    assert_eq!(
        bench.faulty_commands(),
        faulty,
        "no copy refused by the card"
    );
    assert_eq!(
        shared.state(),
        OutputState::Running,
        "never failed: {}",
        bench.status()
    );
    let pattern = bench.show_a_pattern(&shared);
    // The second image from now is launched after the pattern was sent.
    assert!(bench.presents_more(window, &shared, 2));
    bench.assert_output_holds(&shared, &pattern);
    assert_eq!(bench.form_of(window).number(), form, "the form stays");
}

/// A change of the brightness of the display alone (its headroom now) is said for the window by
/// `present.hdr_changed`, counted, and configures nothing: the surface kept as it is, its mode
/// not set again, no image lost, the output presenting on. It holds for the profile `sdr` alone,
/// the one coded today: once the profiles of `presentation-L3` are, a headroom that changes the
/// profile `auto` chooses configures the surface again (§3.13). Fault seen failing: the surface
/// configured again for a range that changed alone.
#[test]
fn a_change_of_the_brightness_alone_is_said_and_configures_nothing() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let lost = |shared: &OutputShared| presented_and_lost(&shared.counters).1;
    let lost_before = lost(&shared);
    let changes_before = shared.capabilities().2;
    let mut listener = bench.listen(&["present.hdr_changed"]);
    let mut displays = Vec::new();
    bench.client.displays().read(&mut displays);
    let brighter: Vec<_> = displays
        .iter()
        .map(|display| t3dd_platform::DisplayInfo {
            hdr: t3dd_platform::HdrCaps {
                current_headroom: Some(2.0),
                ..display.hdr
            },
            ..*display
        })
        .collect();
    bench
        .events
        .send(OwnedEvent::Displays(brighter))
        .unwrap_or_else(|error| panic!("the displays: {error}"));
    let raw = window.raw();
    let mut heard = Vec::new();
    let said = bench.until(|bench| {
        heard.extend(bench.heard(&mut listener));
        heard.iter().any(|(_, words)| {
            words[0] == u64::from(raw.index()) && words[1] == u64::from(raw.generation().get())
        })
    });
    assert!(said, "the change said for its window: {}", bench.status());
    assert!(
        shared.capabilities().2 > changes_before,
        "the change counted"
    );
    assert_eq!(
        shared
            .configures
            .load(core::sync::atomic::Ordering::Relaxed),
        0,
        "nothing configured"
    );
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "presents on: {}",
        bench.status()
    );
    assert_eq!(lost(&shared), lost_before, "no image lost");
    assert_eq!(shared.state(), OutputState::Running);
}

/// On a surface whose chain carries no 8-bit BGRA, the output is made in 8-bit RGBA, and the image
/// a producer gives in the format the output says (`OutputShared::output_format`) is copied and
/// presented: the card refuses no copy, no list of tapes is lost, no image aborted, none given in
/// another format. An image given in another format is never recorded: counted
/// `format_mismatch`, nothing presented for it, the card refusing nothing. Fault seen failing: the
/// image shown copied into an output of another format (the producer giving 8-bit BGRA, the one
/// format it knew: each copy refused by the card, `gpu.status` counting it faulty, while the
/// output said each image presented).
#[test]
fn an_image_is_shown_on_a_surface_in_rgba() {
    let mut bench = Bench::new(true);
    bench.announce_rgba_only(true);
    let faulty = bench.faulty_commands();
    let window = bench.window();
    assert!(
        bench.presented(window, IMAGES),
        "presented on the surface in RGBA: {}",
        bench.status()
    );
    let shared = bench.shared_of(window);
    assert_eq!(
        shared.output_format(),
        Some(t3dd_gpu::TextureFormat::Rgba8Unorm),
        "the output in the format of its surface"
    );
    let counters = &shared.counters;
    assert_eq!(
        bench.faulty_commands(),
        faulty,
        "no copy refused by the card"
    );
    assert_eq!(
        OutputCounters::read(&counters.tapes_lost),
        0,
        "no list lost: {}",
        bench.status()
    );
    assert_eq!(counters.lost(LostReason::ImageAborted), 0, "none aborted");
    assert_eq!(
        OutputCounters::read(&counters.format_mismatch),
        0,
        "none in another format"
    );
    // A producer that gives another format: never recorded, counted, the list kept.
    bench.shown_format = Some(t3dd_gpu::TextureFormat::Bgra8Unorm);
    assert!(
        bench.until(|_| OutputCounters::read(&counters.format_mismatch) >= IMAGES),
        "the images in another format counted: {}",
        bench.status()
    );
    assert_eq!(bench.faulty_commands(), faulty, "never recorded");
    assert_eq!(
        OutputCounters::read(&counters.tapes_lost),
        0,
        "no list lost: {}",
        bench.status()
    );
    assert_eq!(shared.state(), OutputState::Running, "never failed");
}

/// The mode in service follows `present.mode` and what the surface carries, and is said: on the
/// reference, which carries every mode and reads no signal of the display, `auto` takes the
/// mailbox, said with its reason by `present.status`; `fifo`, written as the session writes it and
/// told to the module while the output runs, is set on the surface by its thread and said by
/// `present.mode_changed`. Faults seen failing: the
/// surface left with the mode its realization chose (`fifo`, said by `present.status`); the
/// setting not followed while the output runs (no event, the mode before kept).
#[test]
fn the_mode_follows_the_setting_and_is_said() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let status = bench.status_now(window);
    assert_eq!(status.mode_asked, "auto");
    assert_eq!(status.mode.as_deref(), Some("mailbox"), "{status:?}");
    assert_eq!(status.mode_reason.as_deref(), Some("no_display_signal"));
    assert_eq!(status.surface_mode.as_deref(), Some("mailbox"));
    let mut listener = bench.listen(&["present.mode_changed"]);
    bench.change_setting(
        PresentBaseSettings::MODE_NAME,
        t3dd_settings::SettingType::to_value(&crate::settings::ModeChoice::Fifo),
    );
    // Waited for by the event the test reads, said after the mode is set on the surface.
    let fifo = u64::from(crate::settings::ModeChoice::Fifo.byte());
    let mut heard = Vec::new();
    assert!(
        bench.until(|bench| {
            heard.extend(bench.heard(&mut listener));
            heard.iter().any(|(_, words)| words[2] == fifo)
        }),
        "the change said: {heard:?} {}",
        bench.status()
    );
    let status = bench.status_now(window);
    assert_eq!(
        status.surface_mode.as_deref(),
        Some("fifo"),
        "set on the surface"
    );
    assert_eq!(status.mode.as_deref(), Some("fifo"));
    assert_eq!(status.mode_reason.as_deref(), Some("chosen"));
}

/// `present.mode` given as the game is launched is the mode of its first image. Fault to see
/// failing: the module started with the mode of the declaration, whatever the launch gives.
#[test]
fn the_mode_given_at_the_launch_is_that_of_the_first_image() {
    let mut bench = Bench::of(&Setup {
        launch: &["--set=present.mode=fifo"],
        ..Setup::new(true)
    });
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let status = bench.status_now(window);
    assert_eq!(status.mode_asked, "fifo");
    assert_eq!(status.mode_reason.as_deref(), Some("chosen"), "{status:?}");
    assert_eq!(status.surface_mode.as_deref(), Some("fifo"));
}

/// `present.status` says the images in flight asked and kept, and why: `auto` keeps one while the
/// work holds; `two`, written as the session writes it and told to the module, keeps two on a device
/// whose rings hold three once the surface is made again with the images of the layer it asks,
/// and one on a device reserved for two, held under `gpu.images_in_flight_capacity`, as the module
/// read it from the device. Fault seen
/// failing: the capacity of the device never read (two kept on a device reserved for two: none
/// left for the image recorded).
#[test]
fn the_images_in_flight_are_said_and_held_under_the_device() {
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
        let in_flight = |bench: &Bench| {
            let status = bench.status_now(window);
            (
                status.in_flight_asked,
                status.in_flight_effective,
                status.in_flight_reason,
            )
        };
        // One, once nothing is late: a machine under load may have been late first.
        bench.change_setting(
            crate::settings::PresentInFlightSettings::AUTO_LATE_IMAGES_NAME,
            SettingValue::Unsigned(1_000),
        );
        let one = ("auto".to_owned(), 1, "auto_one_the_work_holds".to_owned());
        assert!(
            bench.until(|bench| in_flight(bench) == one),
            "{capacity:?}: {:?}",
            in_flight(&bench)
        );
        bench.change_setting(
            PresentBaseSettings::IMAGES_IN_FLIGHT_NAME,
            t3dd_settings::SettingType::to_value(&crate::settings::InFlightChoice::Two),
        );
        // Kept once the surface is made again with the images of the layer the setting asks:
        // its thread makes it at a turn without an image waiting.
        let expected = ("two".to_owned(), kept, reason.to_owned());
        assert!(
            bench.until(|bench| in_flight(bench) == expected),
            "{capacity:?}: {:?}, {}",
            in_flight(&bench),
            bench.status()
        );
    }
}

/// The outputs of one device share the images in flight its rings hold: two windows that ask two
/// images each keep one each, together under `gpu.images_in_flight_capacity` less the image
/// recorded, so that no image finds the region of another taken (request 195); one closed, the other keeps
/// two again. Fault not posed yet: the capacity given whole to each window.
#[test]
fn the_windows_of_a_device_share_its_images_in_flight() {
    let mut bench = Bench::new(true);
    let kept = bench.window();
    let closed = bench.window();
    assert!(bench.presented(kept, 1), "an image presented");
    assert!(bench.presented(closed, 1), "an image presented");
    bench.change_setting(
        PresentBaseSettings::IMAGES_IN_FLIGHT_NAME,
        t3dd_settings::SettingType::to_value(&crate::settings::InFlightChoice::Two),
    );
    let shared = (
        1,
        Some("held_under_gpu.images_in_flight_capacity".to_owned()),
    );
    let in_flight = |bench: &Bench, window| {
        bench
            .status_of(window)
            .map(|status| (status.in_flight_effective, Some(status.in_flight_reason)))
    };
    assert!(
        bench.until(|bench| [kept, closed]
            .iter()
            .all(|window| in_flight(bench, *window).as_ref() == Some(&shared))),
        "one each: {}",
        bench.status()
    );
    bench
        .client
        .request_destroy(closed)
        .unwrap_or_else(|error| panic!("the window closed: {error}"));
    let whole = (2, Some("chosen".to_owned()));
    assert!(
        bench.until(|bench| in_flight(bench, kept).as_ref() == Some(&whole)),
        "two again: {}",
        bench.status()
    );
}

/// The windows of a device whose card is late lose no image for want of a region: together they keep
/// one image fewer in flight than its rings hold, two windows as well as more of them than that;
/// once the card is done, each presents again (request 195). Faults to see failing: the capacity given
/// whole to each window; each window keeping one image however many they are (four in flight for
/// three regions).
#[test]
fn the_windows_of_a_held_card_lose_no_image() {
    /// Fixed (test): the looks of the conductor while the card is held.
    const LOOKS: u32 = 200;
    for windows in [2, 4] {
        let mut bench = Bench::new(true);
        let windows: Vec<WindowId> = (0..windows).map(|_| bench.window()).collect();
        for window in &windows {
            assert!(bench.presented(*window, 1), "{}", bench.status());
        }
        bench.change_setting(
            PresentBaseSettings::IMAGES_IN_FLIGHT_NAME,
            t3dd_settings::SettingType::to_value(&crate::settings::InFlightChoice::Two),
        );
        let outputs: Vec<_> = windows
            .iter()
            .map(|window| (*window, bench.shared_of(*window)))
            .collect();
        let regions = bench.strong_device().images_in_flight_capacity();
        bench.hold_the_card(true);
        let mut most = 0;
        let mut looks = 0;
        assert!(bench.until(|bench| {
            let completed = bench.strong_device().completed(QueueRole::Main);
            let out: u32 = outputs
                .iter()
                .map(|(_, shared)| shared.in_flight.count(Some(completed)))
                .sum();
            most = most.max(out);
            looks += 1;
            assert!(out < regions, "{out} in flight: {}", bench.status());
            looks > LOOKS
        }));
        assert!(most > 0, "the card is late");
        bench.hold_the_card(false);
        for (window, shared) in &outputs {
            assert!(
                bench.presents_more(*window, shared, IMAGES),
                "{}",
                bench.status()
            );
            for reason in [LostReason::NoReserve, LostReason::ImageAborted] {
                assert_eq!(shared.counters.lost(reason), 0, "{}", bench.status());
            }
        }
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
    /// Fixed (test): the rank of `present.output_failed` among the topics heard.
    const FAILED: usize = 0;
    /// Fixed (test): the rank of `present.output_restarted` among the topics heard.
    const RESTARTED: usize = 1;
    /// Fixed (test): the cause `present.surface_refused` as the events carry it: the second code
    /// of the domain `present`, its rank plus one (`present.output_failed`).
    const SURFACE_REFUSED_CAUSE: u64 = 2;

    let mut bench = Bench::new(true);
    let mut listener = bench.listen(&["present.output_failed", "present.output_restarted"]);
    let handoff = Arc::clone(&bench.present_shared().handoff);
    handoff
        .refuse_surfaces
        .store(true, core::sync::atomic::Ordering::Release);
    let journal_before = t3dd_journal::newest_sequence();
    let window = bench.window();
    let bound = crate::settings::PresentOutputSettings::default().max_restarts;
    let mut heard = Vec::new();
    let raw = window.raw();
    let of_window = |words: &t3dd_command::EventPayload| {
        words[0] == u64::from(raw.index()) && words[1] == u64::from(raw.generation().get())
    };
    let cause = SURFACE_REFUSED_CAUSE;
    // Every failure said, the last without a restart.
    assert!(
        bench.until(|bench| {
            heard.extend(bench.heard(&mut listener));
            heard
                .iter()
                .any(|(topic, words)| *topic == FAILED && of_window(words) && words[5] == 0)
        }),
        "the output stays failed past its bound: {} {heard:?}",
        bench.status()
    );
    let of_topic = |rank: usize| -> Vec<t3dd_command::EventPayload> {
        heard
            .iter()
            .filter(|(topic, words)| *topic == rank && of_window(words))
            .map(|(_, words)| *words)
            .collect()
    };
    let failed = of_topic(FAILED);
    let restarted = of_topic(RESTARTED);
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
    assert_eq!(
        bench.commands_applied, bound,
        "each restart applied as the command, not one more"
    );
    let status = bench.status_now(window);
    assert_eq!(status.state, "failed");
    assert_eq!(status.failure.as_deref(), Some("present.surface_refused"));
    assert_eq!(status.restarts_counted, bound);
    assert!(
        status
            .restart_with
            .as_deref()
            .is_some_and(|command| command.starts_with(PresentOutputRunCommand::NAME)),
        "the command that starts it again: {status:?}"
    );
    assert!(t3dd_journal::test_support::settle_within(TEST_WAIT_LIMIT));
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
    // Asked with the module's own word `failure`, from another source: a restart from outside
    // all the same.
    assert!(
        bench.ask_of_output(
            PresentOutputRunCommand::NAME,
            &format!("{{\"output\":\"{window}\",\"reason\":\"failure\"}}")
        ),
        "the restart asked of the output failed"
    );
    assert!(
        bench.presented(window, 1),
        "presents once started again from outside: {}",
        bench.status()
    );
    let status = bench.status_now(window);
    assert_eq!(status.restarts_counted, 0, "a base for its count");
    // A stop poses no restart.
    let _ = bench.heard(&mut listener);
    let applied = bench.commands_applied;
    bench.switch_present(SwitchSense::Off { cascade: false }, ModuleState::Off);
    for _ in 0..STILL_CYCLES {
        bench.serve();
        bench.apply_commands();
    }
    assert_eq!(
        bench.commands_applied, applied,
        "no command posed at the stop"
    );
    assert!(
        bench.heard(&mut listener).is_empty(),
        "nothing failed nor restarted at the stop"
    );
}

/// `the_window_draws_through_the_render_graph` (P1.18): the module opens an output of the graph of
/// rendering under the name of the window, whose one pass is the copy of the image shown; the
/// output of the window holds that image, byte for byte, and `present.output.list` names the
/// output of the graph and says it in force. Fault seen failing: the contribution of the module
/// never deposited (no form, no stage, no image).
#[test]
fn the_window_draws_through_the_render_graph() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image: {}", bench.status());
    let shared = bench.shared_of(window);
    let pattern = bench.show_a_pattern(&shared);
    // The second image from now is launched after the pattern was sent.
    assert!(bench.presents_more(window, &shared, 2));
    bench.assert_output_holds(&shared, &pattern);
    let id = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    let name = crate::graph::output_name(window).unwrap_or_else(|code| panic!("{code}"));
    let opened: Vec<_> = bench.with_graphs(|graphs| graphs.outputs().collect());
    assert_eq!(opened, [(id, name)], "one output, of the window");
    let passes: Vec<_> = bench.form_of(window).form().pass_names().collect();
    assert_eq!(passes, [crate::graph::COPY_PASS]);
    assert!(bench.proved(window), "{}", bench.status());
    let listed = bench.listed(window);
    assert_eq!(listed.graph_output, Some(id.to_text()));
    assert_eq!(bench.status_now(window).graph_output, listed.graph_output);
    assert_eq!(listed.graph_failure, None);
}

/// `every_image_leaves_on_a_card_that_keeps_layouts` (P1.22): on the reference of an API that keeps
/// layouts of images, on every platform: the images after the first are taken by the card, the
/// output holds the image shown, and the form of another module proves itself. Faults seen
/// failing: the layout a pass leaves its texture in unknown to the strict verifier (every image
/// after the first refused: no pattern in the output, no form ever proved); a texture no one laid
/// out declared laid out (the form of the other module on trial for ever).
#[test]
fn every_image_leaves_on_a_card_that_keeps_layouts() {
    let mut bench = Bench::of(&Setup {
        gpu: &PRESENT_GPU_WITH_LAYOUTS,
        ..Setup::new(true)
    });
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image: {}", bench.status());
    let shared = bench.shared_of(window);
    let pattern = bench.show_a_pattern(&shared);
    // The second image from now is launched after the pattern was sent.
    assert!(bench.presents_more(window, &shared, 2));
    bench.assert_output_holds(&shared, &pattern);
    bench.deposit_other(window, &Arc::default());
    assert!(
        bench.until(|bench| bench.graph_facts(window).compiled == 2),
        "the form of both"
    );
    assert!(bench.proved(window), "{}", bench.status());
    assert_eq!(bench.graph_facts(window).forms_rejected, 0);
}

/// `image_nodes_in_gpu_order` (P1.18): with the hooks of the module, the nodes of an image run in
/// the order of the card: the head, the plan and the recording, the lend, the encoding, the
/// submission, the take back, the notice. Fault seen failing: the head placed after the plan (the
/// settings of the stage applied to an image planned already).
#[test]
fn image_nodes_in_gpu_order() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let graph = t3dd_render_graph::image_graph(
        &bench.scheduler.graph_compiler(),
        &bench.form_of(window),
        &crate::graph::PresentHooks::new(&shared),
        crate::MODULE_NAME,
    )
    .unwrap_or_else(|code| panic!("the graph of the image: {code}"));
    let slot = bench
        .scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a place of graph: {error}"));
    if let Err(refused) = bench.scheduler.install_graph(slot, graph) {
        panic!("the graph installed: {}", refused.error);
    }
    let nodes = bench
        .scheduler
        .graph_nodes(slot)
        .unwrap_or_else(|error| panic!("the nodes: {error}"));
    let names: Vec<_> = nodes.iter().map(|node| node.name).collect();
    assert_eq!(
        names,
        [
            "present.root",
            "render_graph.plan",
            "render_graph.record",
            "render_graph.gather",
            "render_graph.lend",
            "render_graph.encode",
            "render_graph.submit",
            "render_graph.take_back",
            "present.notice",
        ]
    );
}

/// `a_window_resized_compiles_nothing` (P1.7, C-10): twenty sizes one after the other, the output
/// made again at each; one compilation since the output of the graph opened, the same stage, the
/// output presenting on. Fault seen failing: the capacity kept in the words of a form without a
/// resource relative to the extent (a compilation at each size past its margin).
#[test]
fn a_window_resized_compiles_nothing() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    let stage = bench.stage_added(window);
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    for step in 1..=SIZES {
        // From one size to twice it, and past.
        let size = SIZE.map(|side| side + side * step / 8);
        let _ = bench.timed_resize(window, &shared, size);
    }
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "presents at its last size"
    );
    let facts = bench.graph_facts(window);
    assert_eq!((facts.compilations_posted, facts.compiled), (1, 1));
    assert_eq!(bench.stage_added(window), stage, "the same stage");
}

/// `a_redraw_asked_by_the_system_copies_nothing` (P1.6, D16): nothing new to show, the system asks
/// an image: the copy is skipped, the output, which holds its image, is presented again. Fault seen
/// failing: `shown` read from the pass recorded alone (the images asked counted empty, none
/// presented).
#[test]
fn a_redraw_asked_by_the_system_copies_nothing() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    bench.producing = false;
    // The last image given may wait for the image after the one under way.
    assert!(bench.presents_more(window, &shared, 2), "presented again");
    let form = bench.form_of(window);
    let recorded = form.counts.recorded.load(Ordering::Relaxed);
    let empty = OutputCounters::read(&shared.counters.empty);
    let planned = form.counts.images.load(Ordering::Relaxed);
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "each image asked presented: {}",
        bench.status()
    );
    assert!(form.counts.images.load(Ordering::Relaxed) > planned);
    assert_eq!(
        form.counts.recorded.load(Ordering::Relaxed),
        recorded,
        "nothing copied"
    );
    assert_eq!(OutputCounters::read(&shared.counters.empty), empty);
}

/// `an_exposed_window_is_drawn_at_rest` (P1.6): nothing new to show, no image asked: the output is
/// at rest. The system asks its window drawn again, as X11 does without a compositor once another
/// window uncovers it: the output presents one image, and rests again. Fault seen failing: the
/// request of the system lost before the stage (the window keeps the hole the other left).
#[test]
fn an_exposed_window_is_drawn_at_rest() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    bench.producing = false;
    // The last image given may wait for the image after the one under way.
    assert!(bench.presents_more(window, &shared, 2), "presented again");
    bench.asking = false;
    let count = || OutputCounters::read(&shared.counters.presented);
    // The images asked before are drawn first.
    let mut at_rest = count();
    let rests = (0..IMAGES).any(|_| {
        bench.middle_cycle();
        count() == core::mem::replace(&mut at_rest, count())
    });
    assert!(rests, "at rest: {}", bench.status());
    bench
        .events
        .send(OwnedEvent::RedrawRequested {
            window: bench.last_native(),
        })
        .unwrap_or_else(|error| panic!("the request said: {error}"));
    assert!(
        bench.presents_more(window, &shared, 1),
        "drawn again: {}",
        bench.status()
    );
    bench.middle_cycle();
    assert_eq!(count(), at_rest + 1, "one image, then at rest");
}

/// `a_copy_switched_off_keeps_the_image_of_the_window` (P1.11): `render_graph.pass.disable` on the
/// copy: the images asked say nothing shown, the output keeps its image while the producer writes
/// another, no form is blamed; the pass switched on again, the window presents that other. Faults
/// seen failing: a pass switched off taken for one that drew (its output presented as new); the
/// copy not declared optional (the command refused).
#[test]
fn a_copy_switched_off_keeps_the_image_of_the_window() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let pattern = bench.show_a_pattern(&shared);
    // The second image from now is launched after the pattern was sent.
    assert!(bench.presents_more(window, &shared, 2));
    let id = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    let args = format!(r#"{{"output":"{}","pass":"present_copy"}}"#, id.to_text());
    let format = shared
        .output_format()
        .unwrap_or_else(|| panic!("the format of the output"));
    let shown = bench
        .shown_in(format)
        .unwrap_or_else(|| panic!("the image shown"));
    let other: Vec<u8> = pattern.iter().map(|byte| !byte).collect();
    for (name, off) in [
        ("render_graph.pass.disable", true),
        ("render_graph.pass.enable", false),
    ] {
        let envelope = bench.call(name, &args);
        let json = t3dd_command::test_support::envelope_json(&bench.commands, &envelope);
        assert_eq!(json["result"]["off"], off, "{json}");
        if off {
            // The images launched before the command are behind the first of these.
            assert!(bench.shows_nothing_more(&shared), "{}", bench.status());
            bench.send_texels(shown, format, &other);
            assert!(bench.shows_nothing_more(&shared), "{}", bench.status());
            bench.assert_output_holds(&shared, &pattern);
        }
    }
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "presented again: {}",
        bench.status()
    );
    bench.assert_output_holds(&shared, &other);
    assert_eq!(bench.graph_facts(window).forms_rejected, 0);
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
}

/// `an_image_of_another_format_is_not_copied` (P1.6): the image shown in another format than the
/// output, which never held one: counted `format_mismatch`, its notice saying nothing shown
/// (`empty`), no pass recorded nor at fault, no image lost by the graph, nothing presented; one in
/// the format of the output is presented. Fault seen failing: the answer « not due » of the pass
/// not read (the copy recorded, refused by the card).
#[test]
fn an_image_of_another_format_is_not_copied() {
    let mut bench = Bench::new(true);
    bench.shown_format = Some(t3dd_gpu::TextureFormat::Rgba8Unorm);
    let window = bench.window();
    assert!(bench.stage_added(window).is_some(), "{}", bench.status());
    let shared = bench.shared_of(window);
    let form = bench.form_of(window);
    let faulty = bench.faulty_commands();
    let counters = &shared.counters;
    assert!(
        bench.until(
            |_| OutputCounters::read(&counters.format_mismatch) >= IMAGES
                && OutputCounters::read(&counters.empty) >= IMAGES
        ),
        "counted: {}",
        bench.status()
    );
    assert_ne!(shared.output_format(), bench.shown_format, "two formats");
    assert_eq!(form.counts.recorded.load(Ordering::Relaxed), 0);
    assert_eq!(form.counts.faults.load(Ordering::Relaxed), 0);
    assert_eq!(form.counts.images_lost.load(Ordering::Relaxed), 0);
    assert_eq!(OutputCounters::read(&counters.presented), 0);
    assert_eq!(bench.faulty_commands(), faulty, "the card refused nothing");
    bench.shown_format = None;
    assert!(bench.presents_more(window, &shared, 1), "in its format");
}

/// `a_case_refused_is_an_image_without_reserve` (P1.8): the card still reading every region of the
/// upload ring, an image is lost and counted `NoReserve`, without a blame on its form; once the card
/// is done with them, the next images leave. Fault seen failing: the loss not written by the plan
/// (the image counted nowhere, the answer of an older one read).
#[test]
fn a_case_refused_is_an_image_without_reserve() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let first = bench.form_of(window).number();
    let work = Arc::new(OtherWork {
        block: true,
        ..OtherWork::default()
    });
    bench.deposit_other(window, &work);
    assert!(
        bench.until(|bench| bench.form_of(window).number() != first
            && bench.graph_facts(window).trial == TrialState::Proved),
        "the form with a block in force"
    );
    // Two in flight: an image that runs now, held with the card, leaves room for the next ones.
    bench.change_setting(
        PresentBaseSettings::IMAGES_IN_FLIGHT_NAME,
        t3dd_settings::SettingType::to_value(&crate::settings::InFlightChoice::Two),
    );
    assert!(
        bench.until(|bench| bench.status_now(window).in_flight_effective == 2),
        "two in flight: {}",
        bench.status()
    );
    let refused = shared.counters.lost(LostReason::NoReserve);
    // Every region sealed at a value the card does not reach.
    bench.hold_the_card(true);
    let device = bench.strong_device();
    let main = device.queues().native(QueueRole::Main);
    let point = t3dd_gpu::TimelinePoint {
        role: QueueRole::Main,
        value: Bench::reference(&device).simulate_submission(main),
    };
    for region in 0..device.upload_ring().regions() {
        assert!(device.hold_image_region(region), "the region {region}");
        assert_eq!(device.upload_ring().seal(region, point), Ok(()));
    }
    drop(device);
    assert!(
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            bench.show_everywhere();
            bench.ask_images();
            bench.cycle();
            shared.counters.lost(LostReason::NoReserve) > refused + u64::from(REPLACED)
        }),
        "the images without a region counted: {}",
        bench.status()
    );
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
    bench.hold_the_card(false);
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "the next images leave"
    );
    assert_eq!(bench.graph_facts(window).forms_rejected, 0);
}

/// `a_form_that_loses_its_images_gives_way_to_the_one_before` (P1.8 (b), C-11): a pass at fault in
/// a new form: its images lost to the bound, `render_graph.form_rejected` said with them, the form
/// before draws again, the same stage and the same output; the output of the window holds the
/// image of the form before all along; `present.output.list` keeps the code. Fault seen failing:
/// the form before given back at the exchange (no form left: the output fails and starts again).
#[test]
fn a_form_that_loses_its_images_gives_way_to_the_one_before() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    let stage = bench.stage_added(window);
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let pattern = bench.show_a_pattern(&shared);
    assert!(bench.presents_more(window, &shared, 2));
    assert!(bench.proved(window), "{}", bench.status());
    let mut listener = bench.listen(&["render_graph.form_rejected"]);
    bench.deposit_other(window, &Arc::new(OtherWork::failing(ALL_FAIL)));
    let mut heard = Vec::new();
    assert!(
        bench.until(|bench| {
            bench.assert_output_holds(&shared, &pattern);
            heard.extend(bench.heard(&mut listener));
            !heard.is_empty()
        }),
        "the form rejected: {}",
        bench.status()
    );
    let id = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    let (slot, generation) = RenderGraphs::words(id);
    let (_, words) = heard[0];
    assert_eq!(words[..2], [slot, generation]);
    assert!(words[2] >= 2, "the images lost, to the bound: {words:?}");
    assert_eq!(words[3], 1, "the form before draws again");
    assert!(bench.proved(window), "{}", bench.status());
    let before = shared.counters.lost(LostReason::ImageAborted);
    assert!(bench.presents_more(window, &shared, IMAGES));
    assert_eq!(
        shared.counters.lost(LostReason::ImageAborted),
        before,
        "no image lost any more"
    );
    bench.assert_output_holds(&shared, &pattern);
    assert_eq!(bench.stage_added(window), stage, "the same stage");
    assert_eq!(bench.graph_of(window), Some(id), "the same output");
    assert_eq!(bench.graph_facts(window).forms_rejected, 1, "once");
    let listed = bench.listed(window);
    assert_eq!((listed.failure, listed.restarts), (None, 0));
    assert_eq!(
        listed.graph_failure.as_deref(),
        Some("render_graph.form_rejected")
    );
}

/// `a_texture_replaced_during_the_image_never_rejects_a_form` (P1.8 (c)): a form on trial, the
/// output of the window replaced between the plan and the pass that draws into it, three images in
/// a row: each lost as an overlap, another asked, the form kept and proved by the next one. Fault
/// seen failing: the publication not compared at the loss (the form rejected at the second image, a
/// window being resized going back to the form before).
#[test]
fn a_texture_replaced_during_the_image_never_rejects_a_form() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let shared = bench.shared_of(window);
    let first = bench.form_of(window).number();
    let before = shared.counters.lost(LostReason::ImageOverlap);
    let work = Arc::new(OtherWork {
        replaces: Some(Arc::clone(&shared)),
        ..OtherWork::failing(REPLACED)
    });
    bench.deposit_other(window, &work);
    assert!(
        bench.until(|bench| bench.form_of(window).number() != first
            && bench.graph_facts(window).trial == TrialState::Proved),
        "the new form proved: {}",
        bench.status()
    );
    assert_eq!(work.faults.load(Ordering::Acquire), 0, "each failure met");
    assert_eq!(
        shared.counters.lost(LostReason::ImageOverlap),
        before + u64::from(REPLACED)
    );
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
    assert_eq!(bench.graph_facts(window).forms_rejected, 0);
    assert!(bench.presents_more(window, &shared, IMAGES));
}

/// `a_proved_form_that_loses_its_images_fails_its_output` (P1.8 (f)): a form that drew, its pass at
/// fault since: images asked again to the bound, then `present.output_failed` for the window, a
/// restart following; the output of the graph is opened again, and the window presents. Fault seen
/// failing: the loss forgotten after the trial (the window still for ever, nothing said).
#[test]
fn a_proved_form_that_loses_its_images_fails_its_output() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let first = bench.form_of(window).number();
    let opened = bench.graph_of(window);
    let work = Arc::new(OtherWork::default());
    bench.deposit_other(window, &work);
    assert!(
        bench.until(|bench| bench.form_of(window).number() != first
            && bench.graph_facts(window).trial == TrialState::Proved),
        "the new form proved: {}",
        bench.status()
    );
    let mut listener = bench.listen(&["present.output_failed"]);
    work.faults.store(ALL_FAIL, Ordering::Release);
    work.stamp.fetch_add(1, Ordering::AcqRel);
    let mut heard = Vec::new();
    assert!(
        bench.until(|bench| {
            heard.extend(bench.heard(&mut listener));
            heard.iter().any(|(_, words)| of_window(window, words))
        }),
        "the failure said: {}",
        bench.status()
    );
    assert_eq!(heard[0].1[5], 1, "a restart follows: {heard:?}");
    assert!(shared.counters.lost(LostReason::ImageAborted) >= 2);
    // Opened again, without the passes of the other module, which deposits them anew.
    assert!(
        bench.presents_more(window, &shared, IMAGES),
        "presents again: {}",
        bench.status()
    );
    assert_ne!(bench.graph_of(window), opened, "opened again");
    let listed = bench.listed(window);
    assert_eq!(listed.restarts, 1);
    assert!(
        listed
            .failure
            .is_some_and(|code| code.starts_with("render_graph."))
    );
}

/// `a_first_form_that_fails_fails_its_output` (P1.8 (d)): the first form at fault, at each opening
/// of its output: no form drew before it, so the output fails, starts again within
/// `present.output.max_restarts`, then stays failed, each failure said, never an image presented.
/// Fault seen failing: the form before asked without one (the window empty, nothing said).
#[test]
fn a_first_form_that_fails_fails_its_output() {
    let mut bench = Bench::new(true);
    let (listed, presented) = bench.fails_from_its_first_form(|bench, window| {
        bench.deposit_other(window, &Arc::new(OtherWork::failing(ALL_FAIL)));
    });
    assert_eq!(
        listed.failure.as_deref(),
        Some("render_graph.unknown_resource"),
        "the code of its pass"
    );
    assert_eq!(presented, 0);
}

/// The output fails by the code of its pass though another image of the form is being made as the
/// point of service gives it up: its thread asked one after the last the bound allows. The pass of
/// that image is held until the failure is said. Fault seen failing: the end of the last image
/// begun read for the one that gave the form up (`render_graph.form_rejected`).
#[test]
fn a_form_given_up_says_its_pass_while_another_image_is_made() {
    let mut bench = Bench::new(true);
    let bound = t3dd_render_graph::settings::RenderGraphTrialSettings::default().lost_images;
    let recorded = Arc::new(AtomicU32::new(0));
    let released = Arc::new(AtomicBool::new(false));
    let (count, go) = (Arc::clone(&recorded), Arc::clone(&released));
    let work = Arc::new(OtherWork {
        recorded: Some(Box::new(move |_| {
            if count.fetch_add(1, Ordering::AcqRel) == bound {
                let _ = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                    go.load(Ordering::Acquire)
                });
            }
        })),
        ..OtherWork::failing(ALL_FAIL)
    });
    let window = bench
        .client
        .request_create(&window_spec())
        .unwrap_or_else(|error| panic!("a window: {error}"));
    let mut deposited = false;
    let first = bench.until(|bench| {
        if !deposited && bench.graph_of(window).is_some() {
            bench.deposit_other(window, &work);
            deposited = true;
        }
        recorded.load(Ordering::Acquire) > 0
    });
    assert!(first, "a first image: {}", bench.status());
    // No point of service from here: the images come to the bound, then one more, held. Asked of the
    // output itself, as its thread asks one: its stage may be too new to be known to the board.
    let shared = bench.shared_of(window);
    let held = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        shared.ask_image();
        bench.cycle();
        recorded.load(Ordering::Acquire) > bound
    });
    let mut failure = None;
    let said = held
        && until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            bench.serve();
            failure = bench.listed(window).failure;
            failure.is_some()
        });
    released.store(true, Ordering::Release);
    assert!(held, "an image past the bound: {}", bench.status());
    assert!(said, "the output fails: {}", bench.status());
    assert_eq!(
        failure.as_deref(),
        Some("render_graph.unknown_resource"),
        "the code of its pass"
    );
}

/// A first form whose images end before their plan, its head at fault, fails its output within the
/// bound: the outcome says no image, never an older one judged in its place. Fault seen failing:
/// the outcome read whether a plan ran or not (no form named, nothing given up, the window empty
/// and nothing said).
#[test]
fn a_first_image_whose_head_fails_fails_its_output() {
    let mut bench = Bench::new(true);
    let (listed, presented) = bench.fails_from_its_first_form(|bench, window| {
        bench
            .shared_of(window)
            .head_faults
            .store(ALL_FAIL, Ordering::Release);
    });
    assert_eq!(
        listed.failure.as_deref(),
        Some("render_graph.form_rejected")
    );
    assert_eq!(presented, 0);
}

/// A new form whose head fails gives way to the one before at the bound, as one whose pass fails:
/// the last image planned is of the form before, which is not blamed for it. Fault seen failing:
/// the outcome read whether a plan ran or not (the form before named, in force no more: the answer
/// dropped, the window still for ever).
#[test]
fn a_new_form_whose_head_fails_gives_way_to_the_one_before() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let shared = bench.shared_of(window);
    let id = bench.graph_of(window);
    let first = bench.form_of(window).number();
    shared.head_after.store(first, Ordering::Release);
    // As many as the bound: the graph of the form before, made again, runs.
    let lost = t3dd_render_graph::settings::RenderGraphTrialSettings::default().lost_images;
    shared.head_faults.store(lost, Ordering::Release);
    bench.deposit_other(window, &Arc::new(OtherWork::default()));
    assert!(
        bench.until(|bench| bench.graph_facts(window).forms_rejected == 1),
        "the form rejected: {}",
        bench.status()
    );
    assert!(bench.proved(window), "{}", bench.status());
    assert!(bench.presents_more(window, &shared, IMAGES));
    assert_eq!(bench.graph_of(window), id, "the same output");
    assert_eq!(bench.form_of(window).form().pass_names().count(), 1);
}

/// The form before cannot be made again: the form rejected stays so, nothing is left to draw, and
/// the output fails by that code, then starts again and presents. Fault seen failing: the refusal
/// taken for a graph given already (the window still for ever).
#[test]
fn a_form_before_refused_fails_the_output() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let opened = bench.graph_of(window);
    bench.with_graphs(|graphs| {
        graphs.faults.no_graph_before = Some(t3dd_render_graph::codes::OVER_LIMITS);
    });
    bench.deposit_other(window, &Arc::new(OtherWork::failing(ALL_FAIL)));
    assert!(
        bench.until(|bench| bench.listed(window).restarts == 1),
        "started again: {}",
        bench.status()
    );
    assert_eq!(
        bench.listed(window).failure.as_deref(),
        Some("render_graph.over_limits")
    );
    let shared = bench.shared_of(window);
    assert!(bench.presents_more(window, &shared, IMAGES));
    assert_ne!(bench.graph_of(window), opened, "opened again");
}

/// A first compilation interrupted leaves no form and is not posted again of itself: the output
/// fails, said, and opens again, whose compilation gives its form; interrupted each time, it stays
/// failed at the bound. Fault seen failing: the interruption only counted (no stage, no error, the
/// window empty for ever).
#[test]
fn a_first_compilation_interrupted_starts_the_output_again() {
    let mut bench = Bench::new(true);
    bench.with_graphs(|graphs| graphs.faults.interrupted = 1);
    let window = bench.window();
    assert!(bench.presented(window, 1), "{}", bench.status());
    let listed = bench.listed(window);
    assert_eq!(listed.restarts, 1);
    assert_eq!(
        listed.failure.as_deref(),
        Some("render_graph.compile_interrupted")
    );
    bench.with_graphs(|graphs| graphs.faults.interrupted = ALL_FAIL);
    let (listed, presented) = bench.fails_from_its_first_form(|_, _| {});
    assert_eq!(
        listed.failure.as_deref(),
        Some("render_graph.compile_interrupted")
    );
    assert_eq!(presented, 0);
}

/// A panic of the node of notice costs its image alone, counted: the window goes on, and nothing
/// starts again; at each image, the output fails by its cause at the bound. Fault seen failing: the
/// panic let out of the node (suspended for good by the scheduler, the window presents nothing
/// more, and nothing says it).
#[test]
fn a_panic_of_the_notice_loses_one_image_and_fails_at_the_bound() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let shared = bench.shared_of(window);
    shared.notice_panics.store(1, Ordering::Release);
    assert!(
        bench.until(|_| shared.notice_panics.load(Ordering::Acquire) == 0),
        "the panic played"
    );
    assert!(bench.presents_more(window, &shared, IMAGES), "it goes on");
    let aborted = LostReason::ImageAborted;
    assert_eq!(shared.counters.lost(aborted), 1);
    assert_eq!(bench.listed(window).restarts, 0);
    let (listed, presented) = bench.fails_from_its_first_form(|bench, window| {
        bench
            .shared_of(window)
            .notice_panics
            .store(ALL_FAIL, Ordering::Release);
    });
    assert_eq!(listed.failure.as_deref(), Some("present.node_panicked"));
    assert_eq!(presented, 0);
}

/// A panic of a node of the card, at the encoding or at the submission, costs its image alone,
/// counted, and the window goes on; at each image, the output fails at the bound, said, and opens
/// again as often as its policy says. Fault seen failing: the panic let out of the node (issue 111:
/// the scheduler suspends it for good, the images after end well without an encoding or a
/// submission, the window still for ever and nothing said).
#[test]
fn a_panic_of_the_card_loses_one_image_and_fails_at_the_bound() {
    for step in [
        CardStep::EncodePlan,
        CardStep::Encode,
        CardStep::Submit,
        CardStep::Submitted,
    ] {
        let mut bench = Bench::new(true);
        let window = bench.window();
        assert!(bench.presented(window, 1), "an image presented");
        assert!(bench.proved(window), "{}", bench.status());
        let shared = bench.shared_of(window);
        let device = bench.strong_device();
        device.panic_for_tests(step, 1);
        assert!(
            bench.until(|_| device.panics_left_for_tests(step) == 0),
            "{step:?}: the panic played"
        );
        assert!(
            bench.presents_more(window, &shared, IMAGES),
            "{step:?}: it goes on"
        );
        assert_eq!(shared.counters.lost(LostReason::ImageAborted), 1);
        assert_eq!(bench.listed(window).restarts, 0);
        drop(device);
        drop(bench);
        // Every submission that panics, the empty ones that prove the end of a region included, opens
        // no region again: the images that find theirs in doubt count against the bound too.
        let mut bench = Bench::new(true);
        let (listed, presented) = bench.fails_from_its_first_form(|bench, _| {
            bench.strong_device().panic_for_tests(step, ALL_FAIL);
        });
        assert_eq!(
            listed.failure.as_deref(),
            Some("render_graph.form_rejected"),
            "{step:?}"
        );
        assert_eq!(presented, 0, "{step:?}");
    }
}

/// A graph opened again on the thread that runs on is a run of its own: held as long as
/// `present.output.healthy_run_ms`, its next failure is counted from nothing. Fault that turns it
/// red: the run counted from the start of a thread alone (failures days apart add up to the bound,
/// and the window stays failed).
#[test]
fn a_graph_that_ran_well_since_it_was_opened_again_counts_from_nothing() {
    /// Fixed (test): the least of `present.output.healthy_run_ms`, and what passes it.
    const HEALTHY_MS: u64 = 1_000;
    const PAST_MS: u64 = 1_100;
    let mut bench = Bench::new(true);
    bench.change_setting(
        "present.output.healthy_run_ms",
        SettingValue::Unsigned(HEALTHY_MS),
    );
    bench.change_setting("present.output.max_restarts", SettingValue::Unsigned(1));
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let lost = t3dd_render_graph::settings::RenderGraphTrialSettings::default().lost_images;
    for restarts in 1..=2 {
        assert!(bench.proved(window), "{}", bench.status());
        std::thread::sleep(Duration::from_millis(PAST_MS));
        shared.notice_panics.store(lost, Ordering::Release);
        assert!(
            bench.until(|bench| bench.listed(window).restarts == restarts),
            "started again, {restarts}: {}",
            bench.status()
        );
        assert!(
            bench.presents_more(window, &shared, IMAGES),
            "{}",
            bench.status()
        );
    }
}

/// A command the card skips for a fault of its own is a fault of the form that recorded it: the
/// new form never proves itself by images the card did not run whole, and gives way to the one
/// before at the bound; first of its output, it fails it by the code of the command. Fault seen
/// failing: such an image taken for one that left (the form proved, the form before given back).
#[test]
fn a_command_at_fault_rejects_its_form() {
    assert_copies_rejected(Copied::PastTheEdge, "faulty", &["gpu.out_of_bounds"]);
}

/// A form that names a texture destroyed for good is given up at the bound instead of trying for
/// ever, everything recorded again at each image and nothing said; first of its output, it fails it by the
/// code of the texture. The producer of the image shown publishes at each image meanwhile, its
/// textures kept. Faults seen failing: such images never counted; an image not counted because any
/// texture was published, there or not.
#[test]
fn a_form_that_names_a_texture_gone_for_good_is_given_up() {
    // Destroyed, then released at a point of service: either.
    let codes = ["gpu.use_after_destroy", "gpu.stale_handle"];
    assert_copies_rejected(Copied::Gone, "object_gone", &codes);
}

/// Fails unless a form whose pass copies `copied` gives way to the one before, and fails its output
/// by one of `codes` when it is the first. The images shown meanwhile without the copy are said by
/// `present.status`, for `reason` (request 190). Fault to see failing: such images counted as presented, and
/// nothing more.
#[track_caller]
fn assert_copies_rejected(copied: Copied, reason: &str, codes: &[&str]) {
    let work = || {
        Arc::new(OtherWork {
            copies: Some(copied),
            ..OtherWork::default()
        })
    };
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let id = bench.graph_of(window);
    let whole = bench.status_now(window);
    assert_eq!(whole.presented_incomplete, 0, "every image whole");
    assert_eq!(whole.incomplete_reason, None);
    bench.deposit_other(window, &work());
    assert!(
        bench.until(|bench| bench.status_now(window).presented_incomplete > 0),
        "shown without the copy: {}",
        bench.status()
    );
    let said = bench.status_now(window).incomplete_reason;
    assert_eq!(said.as_deref(), Some(reason));
    assert!(
        bench.until(|bench| bench.graph_facts(window).forms_rejected == 1),
        "the form rejected: {:?}",
        bench.graph_facts(window)
    );
    assert!(bench.proved(window), "{}", bench.status());
    assert_eq!(bench.graph_of(window), id, "the same output");
    assert_eq!(bench.form_of(window).form().pass_names().count(), 1);
    let (listed, presented) = bench.fails_from_its_first_form(|bench, window| {
        bench.deposit_other(window, &work());
    });
    assert!(
        listed
            .failure
            .as_deref()
            .is_some_and(|code| codes.contains(&code)),
        "{:?}",
        listed.failure
    );
    assert_ne!(presented, 0, "shown without the command skipped");
}

/// `a_hidden_window_takes_its_form_and_proves_it_on_return` (P1.7): a window hidden asks no image;
/// a new form is compiled and exchanged all the same, and stays on trial, the form before held;
/// shown again, the first image of the new form proves it, and the form before is given back.
/// Fault seen failing: the form proved at the exchange (the form before given back while nothing
/// drew).
#[test]
fn a_hidden_window_takes_its_form_and_proves_it_on_return() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    assert!(bench.proved(window), "{}", bench.status());
    let shared = bench.shared_of(window);
    let entry = bench.entry_of(window);
    entry.hide_for_tests(true);
    // The image under way as the window was hidden ends, however late.
    bench.images_come_home(window);
    let rendered = OutputCounters::read(&shared.counters.rendered);
    bench.deposit_other(window, &Arc::new(OtherWork::default()));
    assert!(
        bench.until(|bench| bench.listed(window).graph_state.as_deref() == Some("on_trial")),
        "exchanged while hidden: {}",
        bench.status()
    );
    for _ in 0..HELD_CYCLES {
        bench.serve();
        bench.ask_images();
        bench.cycle();
        // The turn an image needs to end, were one asked: cycles run at once would count none.
        std::thread::sleep(HELD_STEP_GAP);
    }
    // Were one launched by the last of these cycles, it is counted too.
    bench.images_come_home(window);
    assert_eq!(
        OutputCounters::read(&shared.counters.rendered),
        rendered,
        "no image while hidden"
    );
    let facts = bench.graph_facts(window);
    assert_eq!((facts.trial, facts.forms_held), (TrialState::OnTrial, 2));
    entry.hide_for_tests(false);
    assert!(bench.proved(window), "{}", bench.status());
    assert!(
        bench.until(|bench| bench.graph_facts(window).forms_held == 1),
        "the form before given back"
    );
    assert!(bench.presents_more(window, &shared, 1));
}

/// `module_reload_recompiles_in_place` (P1.7, D10): a module that adds passes to the window goes
/// and comes back: it withdraws its contribution, then deposits it again; the form is replaced in
/// place each time, the output of the graph, the stage and the window kept, no image lost to a
/// fault. Fault seen failing: the output closed as a contribution goes (another output, another
/// stage).
#[test]
fn module_reload_recompiles_in_place() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    let stage = bench.stage_added(window);
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    let id = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    let passes = |bench: &mut Bench| bench.form_of(window).form().pass_names().count();
    for expected in [2, 1, 2] {
        if expected == 2 {
            bench.deposit_other(window, &Arc::new(OtherWork::default()));
        } else {
            let withdrawn =
                bench.with_graphs(|graphs| graphs.sink().withdraw(id, OTHER_CONTRIBUTION));
            assert_eq!(withdrawn, Ok(()));
        }
        assert!(
            bench.until(|bench| passes(bench) == expected
                && bench.graph_facts(window).trial == TrialState::Proved),
            "{expected} passes drawn: {}",
            bench.status()
        );
    }
    assert_eq!(bench.graph_of(window), Some(id), "the same output");
    assert_eq!(bench.stage_added(window), stage, "the same stage");
    assert!(
        Arc::ptr_eq(&shared, &bench.shared_of(window)),
        "its thread never started again"
    );
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
}

/// `a_fault_on_one_window_leaves_the_other_running` (P1.15, D11): two windows of one device, a pass
/// at fault on the first: its form is rejected; the second keeps its form, loses no image to a
/// fault, and presents on. Fault seen failing: the rejection applied to every output.
#[test]
fn a_fault_on_one_window_leaves_the_other_running() {
    let mut bench = Bench::new(true);
    let first = bench.window();
    let second = bench.window();
    for window in [first, second] {
        assert!(bench.presented(window, 1), "each presents");
        assert!(bench.proved(window), "{}", bench.status());
    }
    let form = bench.form_of(second).number();
    bench.deposit_other(first, &Arc::new(OtherWork::failing(ALL_FAIL)));
    assert!(
        bench.until(|bench| bench.graph_facts(first).forms_rejected == 1),
        "the form of the first rejected: {}",
        bench.status()
    );
    let shared = bench.shared_of(second);
    assert!(bench.presents_more(second, &shared, IMAGES), "presents on");
    assert_eq!(bench.form_of(second).number(), form, "the same form");
    assert_eq!(bench.graph_facts(second).forms_rejected, 0);
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
    let shared = bench.shared_of(first);
    assert!(bench.presents_more(first, &shared, 1), "the first again");
}

/// An image lost on its way to the screen, its stage at rest, is drawn again by itself: the window
/// never keeps what it showed before a change. Here the queue is held past
/// `present.queue_retry_periods`, then let go; nothing else asks an image. Fault seen failing: no
/// image asked for the one lost (request 189, request 197).
#[test]
fn an_image_lost_at_rest_is_drawn_again() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    bench.producing = false;
    assert!(
        bench.comes_to_rest(&shared, false),
        "at rest, no image comes"
    );
    let presented = OutputCounters::read(&shared.counters.presented);
    let device = bench.strong_device();
    let main = device.queues().native(QueueRole::Main);
    Bench::reference(&device).hold_token(main, true);
    bench.ask_images();
    let turn = |bench: &mut Bench, done: &dyn Fn() -> bool| {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            bench.serve();
            bench.cycle();
            done()
        })
    };
    assert!(
        turn(&mut bench, &|| {
            shared.counters.lost(LostReason::RejectedByApi) > 0
        }),
        "the image is lost, its queue held: {}",
        bench.status()
    );
    Bench::reference(&device).hold_token(main, false);
    assert!(
        turn(&mut bench, &|| {
            OutputCounters::read(&shared.counters.presented) > presented
        }),
        "drawn again by itself: {}",
        bench.status()
    );
}
