//! The module `screen_pass` in a host of the modules, with `gpu` on the reference and `shader`, no
//! package of shaders anywhere
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.10, PF.13): what its status and its event say, what a producer sees as it goes and comes back.

use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_base::{
    EngineError, HasErrorCode as _, HostKind, HostSet, ModuleName, MonotonicClock, NO_MODULES,
};
use t3dd_command::test_support::{
    Heard, KeptAnswers, TestServiceLot, envelope_json, local_person, test_registry_builder,
};
use t3dd_command::{CallRequest, CallTicket, Capabilities, HostFacts, Registry};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_gpu::reference::REFERENCE_REALIZATION;
use t3dd_gpu::{BackendChoice, GpuModule, GpuSettings, TextureFormat};
use t3dd_module::test_support::{
    PrepareGiven, SilentLoadingRelay, TEST_DEDICATED_THREADS, host_values, prepare, types_of,
};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleOpener, ModuleState, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServeLent, ServiceContext, StartOutput,
    StopContext, Switch, SwitchSense,
};
use t3dd_present::SDR_FORMATS;
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::Scheduler;
use t3dd_tasks::test_support::test_scheduler;
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

use crate::error::ScreenPassError;
use crate::{ScreenPass, ScreenPassFollow, screen_pass};

static GPU_ON_REFERENCE: GpuModule = GpuModule::new(&[], Some(REFERENCE_REALIZATION));
static GPU: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &GPU_ON_REFERENCE,
);
static SHADER: PresentModule = PresentModule::new(
    t3dd_shader::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &t3dd_shader::MODULE,
);
/// The module of the tests, without the windows and their graph, which it reaches only through what
/// a producer gives it.
static SCREEN_PASS: PresentModule = PresentModule::new(
    crate::MODULE_NAME,
    &[t3dd_shader::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &crate::MODULE,
);
static PRODUCER: PresentModule = PresentModule::new(
    ModuleName("test_producer"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &Producer,
);

/// Fixed (test): the events read at once at most.
const EVENTS_READ: usize = 16;
/// Fixed (test): the points of service after which every service asked before is given.
const SETTLED_SERVICES: u32 = 8;

/// The services of the producer of the tests: how many it was asked, counted since its start. One
/// test alone reads it.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// A producer of images: it follows the final pass, and counts the services it is asked.
struct Producer;

impl ModuleDefinition for Producer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Follows {
            opener: context.opener().clone(),
            follow: None,
        }))
    }
}

/// The producer, prepared then running.
struct Follows {
    opener: ModuleOpener,
    follow: Option<ScreenPassFollow>,
}

impl PreparedModule for Follows {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        self.opener.request_service();
        Ok(self)
    }
}

impl RunningModule for Follows {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        ASKED.fetch_add(1, Ordering::Relaxed);
        if self.follow.is_none() {
            self.follow =
                screen_pass(ctx.world).map(|pass| pass.follow(self.opener.service_requester()));
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// A host of the modules, its first window of loading open.
struct Hosted {
    host: ModuleHost,
    world: World,
    commands: Arc<Registry>,
    lot: TestServiceLot,
    // Dropped last: the threads of the modules run on it.
    _scheduler: Scheduler,
}

impl Hosted {
    fn new(modules: &[&'static PresentModule]) -> Self {
        let scheduler = test_scheduler(&one_level_machine(TEST_CORES))
            .unwrap_or_else(|error| panic!("the scheduler: {error}"));
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            modules,
            NO_MODULES,
            host_values(TEST_DEDICATED_THREADS),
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
        let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(GpuSettings {
            backend: BackendChoice::Reference,
            ..GpuSettings::default()
        })];
        let given = PrepareGiven {
            facts: &FactSet::new(),
            settings: &settings,
            clock,
        };
        prepare(&mut host, &scheduler, &commands, &given, &|_| true)
            .unwrap_or_else(|error| panic!("the preparation: {error}"));
        host.open_first_loading(Box::new(SilentLoadingRelay));
        let world =
            test_world(types_of(&host)).unwrap_or_else(|error| panic!("the world: {error}"));
        let lot = TestServiceLot::open(&commands)
            .unwrap_or_else(|error| panic!("the service lot: {error}"));
        Self {
            host,
            world,
            commands,
            lot,
            _scheduler: scheduler,
        }
    }

    /// One point of service of the host.
    fn serve(&mut self) {
        let wanted = self.host.board().wanted_generation();
        self.host.graphs_in_force(wanted);
        let _ = self.host.serve(
            &mut ServiceContext::main(&mut self.world),
            ServeLent {
                settings: None,
                budget: None,
            },
        );
    }

    /// Serves the host until `done`, at most the wait of a test.
    #[track_caller]
    fn serves_until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            if done(self) {
                return true;
            }
            self.serve();
            false
        });
        assert!(came, "{what}");
    }

    /// The rows of `screen_pass.status`: the profile, the format, the state and the reason of each.
    fn rows(&mut self) -> Vec<[String; 4]> {
        let mut person = local_person(false);
        let request = CallRequest::json("screen_pass.status", "{}");
        let envelope = match self.commands.call(&mut person, request) {
            CallTicket::Ready(envelope) => envelope,
            CallTicket::Queued(invocation) => {
                let mut answers = KeptAnswers::default();
                let _ = self.lot.run(&self.commands, &mut self.world);
                answers
                    .take(&self.commands, invocation)
                    .unwrap_or_else(|| panic!("the status answers"))
            }
        };
        let answer = envelope_json(&self.commands, &envelope);
        let rows = answer["result"]["rows"]
            .as_array()
            .unwrap_or_else(|| panic!("the rows: {answer}"));
        rows.iter()
            .map(|row| {
                ["profile", "format", "state", "reason"]
                    .map(|field| row[field].as_str().unwrap_or_default().to_owned())
            })
            .collect()
    }

    /// The state and the reason of each line of the standard range.
    fn standard(&mut self) -> Vec<[String; 2]> {
        let rows = self.rows();
        rows.into_iter()
            .filter(|[profile, ..]| profile == "sdr")
            .map(|[_, _, state, reason]| [state, reason])
            .collect()
    }

    /// Switches the module `name` by `sense`, then serves until it is `state`.
    #[track_caller]
    fn switch(&mut self, name: &'static str, sense: SwitchSense, state: ModuleState) {
        let _ = self
            .host
            .board()
            .request(
                name,
                Switch {
                    sense,
                    admin: true,
                    invocation: 0,
                },
            )
            .unwrap_or_else(|error| panic!("the switch of {name}: {error}"));
        self.serves_until(name, |hosted| {
            hosted.host.board().state_of(name) == Some(state)
        });
    }

    /// The final pass, on.
    fn pass(&self) -> Arc<ScreenPass> {
        screen_pass(&self.world).unwrap_or_else(|| panic!("the final pass is on"))
    }

    /// Serves until no line of the standard range waits any more: the loading ended.
    #[track_caller]
    fn loaded(&mut self) {
        self.serves_until("the loading ends", |hosted| {
            hosted
                .standard()
                .iter()
                .all(|[state, _]| state != "waiting")
        });
    }
}

/// The number of each code published never moves. Fault seen failing: two codes changed place.
#[test]
fn the_numbers_of_the_codes_do_not_move() {
    t3dd_base::test_support::codes_keep_their_numbers(
        &crate::codes::LIST,
        &[
            "screen_pass.shader_absent",
            "screen_pass.pipeline_refused",
            "screen_pass.profile_blocked",
            "screen_pass.not_ready",
            "screen_pass.format_unserved",
            "screen_pass.color_space_unserved",
        ],
    );
}

/// Without a package: one line per format of the standard range, refused once the loading ended,
/// one per closed profile, then one per format of the covers, each with its reason; the event says
/// each format once, by the numbers its manual gives. Fault to be seen: the reason of a line left
/// out of its row; the words of the event exchanged.
#[test]
fn the_status_says_each_line_and_why() {
    let mut hosted = Hosted::new(&[&GPU, &SHADER, &SCREEN_PASS]);
    let mut heard = Heard::of(&hosted.commands, &["screen_pass.unavailable"])
        .unwrap_or_else(|error| panic!("the event: {error}"));
    hosted.serves_until("the module is on", |hosted| {
        screen_pass(&hosted.world).is_some()
    });
    hosted.loaded();
    let absent = ScreenPassError::ShaderAbsent.code().as_str();
    let closed = ScreenPassError::ProfileBlocked.code().as_str();
    let row = |profile: &str, format: TextureFormat, state: &str| {
        [profile, format.as_str(), state].map(str::to_owned)
    };
    let half = TextureFormat::Rgba16Float;
    let wanted = [
        (row("sdr", SDR_FORMATS[0], "refused"), absent),
        (row("sdr", SDR_FORMATS[1], "refused"), absent),
        (row("extended_linear", half, "blocked"), closed),
        (row("hdr10_pq", half, "blocked"), closed),
        (row("hlg", half, "blocked"), closed),
        // The covers of a view, whose absence the event leaves to the plan of a painted window.
        (row("sdr", SDR_FORMATS[0], "refused"), absent),
        (row("sdr", SDR_FORMATS[1], "refused"), absent),
    ];
    let rows = hosted.rows();
    assert_eq!(rows.len(), wanted.len(), "{rows:?}");
    for ([profile, format, state, reason], (wanted, code)) in rows.into_iter().zip(wanted) {
        assert!(reason.starts_with(code), "{profile}: {reason}");
        assert_eq!([profile, format, state], wanted);
    }
    let said: Vec<[u64; 2]> = heard
        .since(&hosted.commands, EVENTS_READ)
        .iter()
        .map(|(_, words)| [words[0], words[1]])
        .collect();
    let code = crate::codes::LIST.number_of(ScreenPassError::ShaderAbsent.code());
    let once =
        SDR_FORMATS.map(|format| [u64::from(t3dd_base::saturated_u32(format.rank())) + 1, code]);
    assert_eq!(said, once);
}

/// The module goes, alone then with `shader`, and comes back: a producer that follows it is told as it
/// goes, no final pass is found while it is off, and a new one, its pipelines asked again, after.
/// Fault to be seen: the followers not asked as the module stops.
#[test]
fn a_module_off_is_told_and_comes_back() {
    let mut hosted = Hosted::new(&[&GPU, &SHADER, &SCREEN_PASS, &PRODUCER]);
    hosted.serves_until("the module is on", |hosted| {
        screen_pass(&hosted.world).is_some() && ASKED.load(Ordering::Relaxed) > 0
    });
    hosted.loaded();
    let off = SwitchSense::Off { cascade: true };
    for name in [crate::MODULE_NAME.0, t3dd_shader::MODULE_NAME.0] {
        let held = hosted.pass();
        // What the producer was asked before is given first: only the stop is counted below.
        for _ in 0..SETTLED_SERVICES {
            hosted.serve();
        }
        // The producer follows the first pass only: it is told of that one.
        let asked = ASKED.load(Ordering::Relaxed);
        hosted.switch(name, off, ModuleState::Off);
        assert!(screen_pass(&hosted.world).is_none(), "{name} off");
        if name == crate::MODULE_NAME.0 {
            hosted.serves_until("the producer is told", |_| {
                ASKED.load(Ordering::Relaxed) > asked
            });
        }
        hosted.switch(crate::MODULE_NAME.0, SwitchSense::On, ModuleState::On);
        assert!(
            !Arc::ptr_eq(&hosted.pass(), &held),
            "another final pass, its pipelines asked again"
        );
        hosted.loaded();
    }
}
