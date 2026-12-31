//! The module `system_ui` in a host of the modules of its own, over the windows of a client: shared
//! by the tests of the module and by those on the main thread.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_base::{MonotonicClock, NO_MODULES};
use t3dd_command::test_support::{
    KeptAnswers, TestServiceLot, envelope_json, local_person, test_registry_builder,
};
use t3dd_command::{CallRequest, CallTicket, HostFacts, Registry, Status};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_module::test_support::{
    PrepareGiven, SilentLoadingRelay, TEST_DEDICATED_THREADS, host_values, prepare, types_of,
};
use t3dd_module::{EngineEnd, ModuleHost, ModuleState, PresentModule, ServeLent, ServiceContext};
use t3dd_platform::conformance::{
    ask_leave, declare_window_state, place_window_state, test_client,
};
use t3dd_platform::{
    PumpOutlets, PumpProducers, WindowBackend, WindowClient, WindowHeader, WindowId, WindowMode,
    WindowPump, WindowSettings, WindowSpec,
};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::Scheduler;
use t3dd_tasks::test_support::test_scheduler;
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

fn sized(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
}

/// Fixed (test): the windows a test may have, the hidden ones of the surfaces comprised.
const WINDOWS: usize = 8;

/// The windows of a test, which no loop serves yet.
pub(crate) fn client() -> WindowClient {
    test_client(sized(WINDOWS), sized(16), sized(2), sized(64))
}

/// The times a person asked to close a window.
pub(crate) static CLOSES_ASKED: AtomicU32 = AtomicU32::new(0);

/// An end of the engine that only counts: the tests ask the loop to leave themselves.
struct NoEnd;

impl EngineEnd for NoEnd {
    fn ask_stop(&self) {
        CLOSES_ASKED.fetch_add(1, Ordering::Relaxed);
    }
    fn stop_and_wait(&self) {}
}

/// Runs the loop of `backend` for `client` on this thread, until it is asked to leave.
pub(crate) fn run_loop(client: &WindowClient, backend: Box<dyn WindowBackend>) {
    let settings = WindowSettings {
        pump_class: t3dd_tasks::DedicatedClass::Critical,
        max: sized(WINDOWS),
        request_capacity: sized(16),
        display_max: sized(2),
        title_max_bytes: sized(64),
        read_retries: 4,
        close_policy: t3dd_platform::settings::ClosePolicy::Stop,
        initial_size_permille: 500,
        pixels_per_line: 16.0,
        notice_capacity: 16,
        surface_release_warn_ms: 250,
        display_poll_ms: 2_000,
    };
    let pump = WindowPump::new(
        None,
        backend,
        PumpProducers::none(),
        client,
        PumpOutlets::default(),
        &settings,
        MonotonicClock::start(),
    )
    .unwrap_or_else(|error| panic!("the loop: {error}"));
    pump.run(&NoEnd)
        .unwrap_or_else(|fault| panic!("the loop left on a fault: {fault}"));
}

/// A host of the module alone, over the reference loop.
pub(crate) struct Hosted {
    pub(crate) host: ModuleHost,
    pub(crate) world: World,
    pub(crate) commands: Arc<Registry>,
    lot: TestServiceLot,
    pub(crate) client: WindowClient,
    // Dropped last: the threads of the modules run on it.
    _scheduler: Scheduler,
}

impl Drop for Hosted {
    fn drop(&mut self) {
        ask_leave(&self.client);
    }
}

impl Hosted {
    /// The module `module` running over the windows of `client`, whose loop runs elsewhere; the loop
    /// is asked to leave as this drops. Its settings are `settings`, and its defaults for the others.
    pub(crate) fn new(
        module: &'static PresentModule,
        client: WindowClient,
        settings: &[Box<dyn SettingSetValue>],
    ) -> Self {
        let scheduler = test_scheduler(&one_level_machine(TEST_CORES))
            .unwrap_or_else(|error| panic!("the scheduler: {error}"));
        let clock = MonotonicClock::start();
        let values = host_values(TEST_DEDICATED_THREADS);
        let mut host = ModuleHost::declare(&[module], NO_MODULES, values, clock)
            .unwrap_or_else(|error| panic!("the host: {error}"));
        let mut builder = test_registry_builder(NO_MODULES, HostFacts::for_tests());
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
        let runner = scheduler.job_runner(Arc::downgrade(&commands));
        assert!(commands.set_runner(Box::new(runner)));
        let given = PrepareGiven {
            facts: &FactSet::new(),
            settings,
            clock,
        };
        prepare(&mut host, &scheduler, &commands, &given, &|_| true)
            .unwrap_or_else(|error| panic!("the preparation: {error}"));
        host.open_first_loading(Box::new(SilentLoadingRelay));
        let mut types = types_of(&host);
        declare_window_state(&mut types);
        let mut world = test_world(types).unwrap_or_else(|error| panic!("the world: {error}"));
        place_window_state(&mut world, &client)
            .unwrap_or_else(|error| panic!("the state of the windows: {error}"));
        let lot = TestServiceLot::open(&commands)
            .unwrap_or_else(|error| panic!("the service lot: {error}"));
        let mut hosted = Self {
            host,
            world,
            commands,
            lot,
            client,
            _scheduler: scheduler,
        };
        hosted.serves_until("the module starts", |hosted| {
            hosted.host.board().state_of(module.name.0) == Some(ModuleState::On)
        });
        hosted
    }

    /// Serves the host until `done`, at most the wait of a test.
    #[track_caller]
    pub(crate) fn serves_until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            if done(self) {
                return true;
            }
            let wanted = self.host.board().wanted_generation();
            self.host.graphs_in_force(wanted);
            let _ = self.host.serve(
                &mut ServiceContext::main(&mut self.world),
                ServeLent {
                    settings: None,
                    budget: None,
                },
            );
            false
        });
        assert!(came, "{what}");
    }

    /// The answer of the command `name` to `args`, the end of its job awaited when it has one.
    pub(crate) fn call(&mut self, name: &str, args: &str) -> String {
        let mut person = local_person(false);
        let request = CallRequest::json(name, args);
        let envelope = match self.commands.call(&mut person, request) {
            CallTicket::Ready(envelope) => envelope,
            CallTicket::Queued(invocation) => {
                let mut answers = KeptAnswers::default();
                let _ = self.lot.run(&self.commands, &mut self.world);
                let mut envelope = answers
                    .take(&self.commands, invocation)
                    .unwrap_or_else(|| panic!("{name} answers"));
                if envelope.status == Status::Pending {
                    let ended = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                        let _ = self.lot.run(&self.commands, &mut self.world);
                        let end = answers.take_final(&self.commands, invocation);
                        end.map(|end| envelope = end).is_some()
                    });
                    assert!(ended, "the job of {name} ends");
                }
                envelope
            }
        };
        envelope_json(&self.commands, &envelope).to_string()
    }

    /// A window whose header is `header`, open.
    pub(crate) fn window(&mut self, header: WindowHeader) -> WindowId {
        let window = ask_window(&self.client, header);
        self.opens(window);
        window
    }

    /// Waits until `window`, asked, is open.
    pub(crate) fn opens(&mut self, window: WindowId) {
        let client = self.client.clone();
        self.serves_until("the window opens", |_| {
            client.window(window).is_ok_and(|view| view.created)
        });
    }
}

/// A window whose header is `header`, asked: the main thread makes it at its next turn.
pub(crate) fn ask_window(client: &WindowClient, header: WindowHeader) -> WindowId {
    client
        .request_create(&WindowSpec {
            title: "header".into(),
            size_px: Some([640, 480]),
            mode: WindowMode::Windowed,
            decorations: header == WindowHeader::System,
            header,
            ime: false,
            placement: t3dd_platform::WindowPlacement::default(),
        })
        .unwrap_or_else(|error| panic!("the window: {error:?}"))
}

/// The arguments naming `window`, then `rest`.
pub(crate) fn args(window: WindowId, rest: &str) -> String {
    let raw = window.raw();
    let (slot, generation) = (raw.index(), raw.generation());
    format!("{{\"window\":\"{slot}v{generation}\"{rest}}}")
}
