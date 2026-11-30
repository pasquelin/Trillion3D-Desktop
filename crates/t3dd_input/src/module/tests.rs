//! The tests of the module `input`, run by the host of the modules as a game runs it: declared,
//! prepared in the background on a scheduler, installed in a world, served, stopped.

use core::any::{Any, TypeId};
use core::num::NonZeroU32;
use std::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName};
use t3dd_base::{MonotonicClock, NanoDuration, SessionSeed, TickIndex, TrackId};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallSource, CallTicket,
    Capabilities, CommandSettingsValues, Envelope, GlobalCommands, Grants, HistoryBounds,
    HistoryStore, HostFacts, MAIN_TRACK, PlayLimits, Registry, RegistryBuilder, ShippedOutput,
    Status, TrackCommands, WorldAccess, WorldRead,
};
use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry, World};
use t3dd_module::{
    ChangeCause, InitialState, LoadFingerprint, ModuleDeclarations, ModuleDefinition, ModuleHost,
    ModuleHostValues, ModuleState, OfferLease, PrepareContext, PrepareInputs, PreparedModule,
    PresentModule, RunningModule, ServeLent, ServiceContext, StartOutput, StopContext,
};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::*;
use crate::commands::INPUT_RESOURCES;
use crate::commands::inject::SimulateResult;
use crate::commands::status::{DeviceDetail, DeviceList, InputStatus, StateList};
use crate::devices::{DeviceKind, InputPath};
use crate::record::{InputKind, NO_WINDOW};
use crate::ring::{EventTime, ProducerRing, Written};

/// What a test gives back: a failure is said by its message.
pub(super) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The track of the tests.
pub(super) const TRACK: TrackId = TrackId::from_raw(0);

/// The directory of the tests: no module beyond those present.
static DIRECTORY: &[KnownModule] = &[];

/// Fixed (structure): the dedicated threads the scheduler of the tests holds at once, far more
/// than a test starts.
const DEDICATED_THREADS: usize = 8;

/// The values of the host of the tests.
fn values() -> ModuleHostValues {
    ModuleHostValues {
        history_records: NonZeroUsize::MIN.saturating_add(255),
        install_budget_fraction: 0.25,
        prepare_warn: NanoDuration(100_000_000),
        max_dedicated_threads: DEDICATED_THREADS,
    }
}

/// The entry of the generated list for `module`, named `name`, requiring `requires`.
pub(super) const fn present(
    name: &'static str,
    requires: &'static [&'static str],
    module: &'static dyn ModuleDefinition,
) -> PresentModule {
    PresentModule {
        name: ModuleName(name),
        extra_domains: &[],
        requires,
        hosts: HostSet::of(&[HostKind::Game, HostKind::Tool]),
        switch_needs_admin: false,
        needs: &[],
        initial_state: InitialState {
            development: true,
            shipped: true,
        },
        module,
        reloadable: false,
        fingerprint: LoadFingerprint {
            toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
            build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
            api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        },
    }
}

/// The module `input` of the game.
pub(super) static P_INPUT: PresentModule = present("input", &[], &MODULE);

/// A scheduler of two workers of frame and one of service, on a machine given rather than
/// read.
pub(super) fn scheduler() -> Outcome<Scheduler> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 4)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    let config = SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        max_participants: Count::Set(4),
        stack_bytes_frame: 256 << 10,
        stack_bytes_service: 256 << 10,
        arena_initial_bytes: Some(64 << 10),
        ..SchedulerConfig::default()
    };
    Ok(Scheduler::start_with(
        &config,
        &topology,
        Box::new(NativeThreads),
    )?)
}

/// A world of the main track, its types those of the tests.
pub(super) fn new_world(types: TypeRegistry) -> Outcome<World> {
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    Ok(World::new(&types.freeze()?, &rules)?)
}

/// The host the registries of the commands of the tests serve: a tool, without a window.
pub(super) fn host_facts() -> HostFacts {
    HostFacts {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x1d),
        steps_per_second: 120,
        project_fingerprint: 0x1d7,
    }
}

/// A frozen registry of the commands with nothing declared.
fn empty_commands() -> Outcome<Arc<Registry>> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let builder = RegistryBuilder::new(DIRECTORY, &settings, host_facts());
    Ok(Arc::new(builder.freeze()?))
}

/// Prepares `host` on `scheduler`, each preparation reading `commands` and `settings`; the
/// modules for which `on` says so start on.
pub(super) fn prepare(
    host: &mut ModuleHost,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    settings: &[Box<dyn SettingSetValue>],
    on: bool,
) -> Result<(), EngineError> {
    let clock = MonotonicClock::start();
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| on,
        &mut |_| {
            settings.iter().fold(
                PrepareInputs::new(Arc::clone(commands), FactSet::new(), clock),
                |inputs, copy| inputs.with_settings(copy.clone_set()),
            )
        },
        &mut |_| {},
    )?;
    host.attach_commands(Arc::clone(commands));
    Ok(())
}

/// What a service point of the tests is lent: no settings service, no budget.
pub(super) fn unbounded() -> ServeLent<'static> {
    ServeLent {
        settings: None,
        budget: None,
    }
}

/// Fixed (structure): the service points the tests give the installations of their modules,
/// one module installed at least at each: more than a test has modules.
const INSTALL_PASSES: usize = 8;

/// The modules `host` prepared, installed in the world of `ctx` by its service points, as node
/// S3 installs them once the graphs of their generation are in force: an installation that
/// failed is the error.
pub(super) fn install(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> Outcome {
    let wanted = host.board().wanted_generation();
    host.graphs_in_force(wanted);
    for _ in 0..INSTALL_PASSES {
        let report = host.serve(ctx, unbounded());
        if report.failed > 0 {
            return Err("an installation failed".into());
        }
        if report.installed == 0 && !report.unfinished {
            return Ok(());
        }
    }
    Err("the installations end within their service points".into())
}

/// A module that requires `input`, takes the ring of the window as the module `window` does,
/// writes an attach and a key on it, and keeps it while it runs.
struct WindowWitness;

impl ModuleDefinition for WindowWitness {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.takes("input", WINDOW_RING);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let mut lease = context.take_offer("input", WINDOW_RING)?;
        let written = lease
            .value_mut()
            .downcast_mut::<ProducerRing>()
            .map(|ring| {
                let time = EventTime::received(t3dd_base::Nanos(1));
                let keyboard = ring.attach(
                    DeviceKind::Keyboard,
                    InputPath::WindowEvents,
                    t3dd_collections::intern("keyboard").ok()?,
                    NO_WINDOW,
                    time,
                );
                let keyboard = keyboard.ok()?;
                Some((
                    ring.kind(),
                    ring.front(keyboard, NO_WINDOW, InputKind::Key, 4, true, time),
                ))
            });
        let Some(Some((ProducerKind::Window, Written::Pushed))) = written else {
            return Err(refusal(
                t3dd_module::codes::OFFER_ABSENT,
                "a key on the ring of the window",
            ));
        };
        Ok(Box::new(Holding { _lease: lease }))
    }
}

/// The witness prepared or running: it holds the lease of the ring.
struct Holding {
    _lease: OfferLease,
}

impl PreparedModule for Holding {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Holding {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static WITNESS: WindowWitness = WindowWitness;
static P_WINDOW: PresentModule = present("window", &["input"], &WITNESS);

/// The types of the world of the tests, as the facade declares them at the launch: the
/// resources each module of `host` declares, before the types are frozen.
pub(super) fn types_of(host: &ModuleHost) -> TypeRegistry {
    let mut types = TypeRegistry::new();
    for (_, declared) in host.declarations() {
        for set in declared.resource_sets() {
            types.declare_resources(set);
        }
    }
    types
}

#[test]
fn the_ring_of_the_window_reaches_the_module_that_requires_input() -> Outcome {
    let scheduler = scheduler()?;
    let commands = empty_commands()?;
    let threads = scheduler.thread_list().len();
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_INPUT, &P_WINDOW], DIRECTORY, values(), clock)?;
    prepare(&mut host, &scheduler, &commands, &[], true)?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    // The witness wrote on the ring of the window: it was offered open, of the producer
    // `Window`.
    assert_eq!(host.state_of("input"), Some(ModuleState::On));
    assert_eq!(host.state_of("window"), Some(ModuleState::On));
    // The ring offered is open: `input.status` says so.
    assert!(
        ctx.world
            .resource::<InputState>()?
            .status()
            .producers
            .iter()
            .any(|producer| producer.producer == "window" && producer.open)
    );
    host.serve(&mut ctx, unbounded());
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert_eq!(host.state_of("input"), Some(ModuleState::Off));
    // Nothing stays: no state in the world, no thread of the module.
    assert!(ctx.world.resource::<InputState>().is_err());
    assert_eq!(scheduler.thread_list().len(), threads);
    scheduler.stop();
    Ok(())
}

/// What the boundary of the main track of the tests reads: its table of reads.
struct BoundaryWorld {
    reads: BoundaryReads,
}

impl WorldRead for BoundaryWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id != TypeId::of::<BoundaryReads>() {
            return false;
        }
        f(&self.reads);
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for BoundaryWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id != TypeId::of::<BoundaryReads>() {
            return false;
        }
        f(&mut self.reads);
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Fixed (structure): the steps a second of the main track of the tests plays.
const STEPS_PER_SECOND: u32 = 120;
/// The duration of one of its steps, in nanoseconds.
const STEP_NS: u64 = 1_000_000_000 / STEPS_PER_SECOND as u64;

/// The limits of the game actions of the tests.
fn play_limits() -> Outcome<PlayLimits> {
    Ok(PlayLimits::with_rules(
        NonZeroU32::new(STEPS_PER_SECOND).ok_or("a rate of steps")?,
    ))
}

/// The gate of the commands of the tests: a person who may call every class, the boundary of
/// the main track, then node S2 on the world of the module, as a service lot runs them.
pub(super) struct Gate {
    registry: Arc<Registry>,
    main: TrackCommands,
    boundary: BoundaryWorld,
    history: HistoryStore,
    global: GlobalCommands,
    source: CallSource,
    tick: u64,
}

impl Gate {
    /// The gate of `registry`.
    pub(super) fn new(registry: &Arc<Registry>) -> Outcome<Self> {
        let limits = play_limits()?;
        let main = registry.open_track(MAIN_TRACK, &limits)?;
        let boundary = BoundaryWorld {
            reads: BoundaryReads::new(&main),
        };
        let mut source = CallSource::interface(1);
        source.set_grants(Grants::interface().grant_all());
        Ok(Self {
            registry: Arc::clone(registry),
            main,
            boundary,
            history: HistoryStore::new(HistoryBounds {
                max_steps: 100,
                max_bytes: 1 << 20,
            }),
            global: registry.open_global().ok_or("the state of node S2 opens")?,
            source,
            tick: 0,
        })
    }

    /// Calls `name` with `args`; its answer, once the service lot that runs it is over.
    pub(super) fn run(&mut self, world: &mut World, name: &str, args: &str) -> Outcome<Envelope> {
        let ticket = self
            .registry
            .call(&mut self.source, CallRequest::json(name, args));
        let invocation = match ticket {
            CallTicket::Ready(envelope) => return Ok(*envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        let limits = play_limits()?;
        t3dd_command::apply_surface_writes(
            &self.registry,
            BoundaryInput {
                world: &mut self.boundary,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: MAIN_TRACK,
                budget: BoundaryBudget::with_defaults(STEP_NS),
                play_limits: limits,
                commands: &mut self.main,
                hook: None,
            },
        );
        t3dd_command::apply_global_writes(
            &self.registry,
            self.global
                .input(world, &mut self.history, TickIndex(self.tick), None, None),
        );
        self.tick += 1;
        while let Some(envelope) = self.registry.take_outbound() {
            if envelope.invocation == invocation {
                return Ok(*envelope);
            }
        }
        Err(format!("{name} answers after its service lot").into())
    }

    /// The result of `name` called with `args`, read as `T`.
    pub(super) fn result<T: t3dd_reflect::Reflect + Clone>(
        &mut self,
        world: &mut World,
        name: &str,
        args: &str,
    ) -> Outcome<T> {
        let envelope = self.run(world, name, args)?;
        if envelope.status != Status::Done {
            return Err(format!("{name}: {:?}", envelope.error).into());
        }
        envelope
            .result_as::<T>()
            .cloned()
            .ok_or_else(|| format!("{name} answers its result").into())
    }

    /// The code `name` called with `args` is refused with.
    pub(super) fn refusal(&mut self, world: &mut World, name: &str, args: &str) -> Outcome<String> {
        self.refused(world, name, args)
            .map(|error| error.code.as_str().to_owned())
    }

    /// The refusal of `name` called with `args`.
    fn refused(&mut self, world: &mut World, name: &str, args: &str) -> Outcome<EngineError> {
        let envelope = self.run(world, name, args)?;
        envelope
            .error
            .map(|error| error.0)
            .ok_or_else(|| format!("{name} is refused").into())
    }
}

/// The host of `present` and the registry of its commands, the board of the host published
/// with it, as the facade builds them, each preparation reading `settings`.
pub(super) fn host_with_commands(
    present: &'static PresentModule,
    scheduler: &Scheduler,
    settings: &[Box<dyn SettingSetValue>],
) -> Outcome<(ModuleHost, Arc<Registry>)> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[present], DIRECTORY, values(), clock)?;
    let values = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &values, host_facts());
    builder.add_set(&crate::commands::SET)?;
    builder.publish(Box::new(host.board()))?;
    let registry = Arc::new(builder.freeze()?);
    prepare(&mut host, scheduler, &registry, settings, true)?;
    Ok((host, registry))
}

#[test]
fn the_commands_read_the_state_of_the_module() -> Outcome {
    let scheduler = scheduler()?;
    let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(InputInjectSettings {
        max_events: 2,
        ..InputInjectSettings::default()
    })];
    let (mut host, registry) = host_with_commands(&P_INPUT, &scheduler, &settings)?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    let mut gate = Gate::new(&registry)?;
    // Every producer, the ring of the window open.
    let status: InputStatus = gate.result(ctx.world, "input.status", "{}")?;
    let open: Vec<&str> = status
        .producers
        .iter()
        .filter(|producer| producer.open)
        .map(|producer| producer.producer.as_str())
        .collect();
    assert_eq!(open, ["window"]);
    // The injected device, and only it when the kind is asked.
    let listed: DeviceList = gate.result(ctx.world, "input.device.list", "{}")?;
    let injected: DeviceList =
        gate.result(ctx.world, "input.device.list", r#"{"kind":"injected"}"#)?;
    assert_eq!(listed, injected);
    let none: DeviceList = gate.result(ctx.world, "input.device.list", r#"{"kind":"gamepad"}"#)?;
    assert!(none.devices.is_empty());
    let device = injected.devices.first().ok_or("an injected device")?;
    assert_eq!(
        (
            device.kind.as_str(),
            device.name.as_str(),
            device.state.as_str()
        ),
        ("injected", "injected-0", "attached")
    );
    // A key and an axis injected: the slot holds them, read without consuming.
    let injected_call = r#"{"events":[{"kind":"key","code":4,"value":[1.0,0.0]},{"kind":"axis","code":1,"value":[0.5,0.0]}]}"#;
    let simulated: SimulateResult =
        gate.result(ctx.world, "input.event.simulate", injected_call)?;
    assert_eq!(simulated.accepted, 2);
    let args = format!(r#"{{"id":"{}"}}"#, device.id);
    let detail: DeviceDetail = gate.result(ctx.world, "input.device.get", &args)?;
    assert_eq!(detail.device, *device);
    assert_eq!(detail.state.held, [4]);
    assert_eq!(detail.state.axes.get(1), Some(&0.5));
    let states: StateList = gate.result(ctx.world, "input.state.get", "{}")?;
    // Every injected device the module opened (`input.inject.devices`), the first written.
    assert_eq!(
        states.devices.len(),
        usize::from(InputInjectSettings::default().devices)
    );
    assert_eq!(states.devices.first(), Some(&detail.state));
    let args = format!(r#"{{"device":"{}"}}"#, device.id);
    let one: StateList = gate.result(ctx.world, "input.state.get", &args)?;
    assert_eq!(one.devices, [detail.state]);
    // More events than `input.inject.max_events`: refused, nothing written.
    let three = r#"{"events":[{"kind":"key","code":5,"value":[1.0,0.0]},{"kind":"key","code":6,"value":[1.0,0.0]},{"kind":"key","code":7,"value":[1.0,0.0]}]}"#;
    assert_eq!(
        gate.refusal(ctx.world, "input.event.simulate", three)?,
        t3dd_command::codes::LIMIT_EXCEEDED.as_str()
    );
    // An element past the slot: refused by its name, nothing written.
    let past = r#"{"events":[{"kind":"key","code":6,"value":[1.0,0.0]},{"kind":"key","code":600,"value":[1.0,0.0]}]}"#;
    assert_eq!(
        gate.refusal(ctx.world, "input.event.simulate", past)?,
        codes::UNKNOWN_CODE.as_str()
    );
    let states: StateList = gate.result(ctx.world, "input.state.get", "{}")?;
    assert_eq!(
        states.devices.first().map(|state| state.held.clone()),
        Some(vec![4])
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn the_module_declares_its_settings_codes_and_offer() -> Outcome {
    let declared = MODULE.declare()?;
    assert_eq!(declared.setting_sets().len(), SETTING_SETS.len());
    assert!(
        declared
            .codes()
            .iter()
            .any(|code| **code == codes::RING_FULL)
    );
    assert_eq!(declared.offered(), [WINDOW_RING]);
    // Its state, a resource of the world, declared for the facade to declare its type.
    assert!(
        declared
            .resource_sets()
            .iter()
            .any(|set| core::ptr::eq(*set, &INPUT_RESOURCES))
    );
    // Pure: a second call declares the same.
    assert!(declared.same_as(&MODULE.declare()?));
    Ok(())
}

#[test]
fn the_commands_inject_touches_and_texts_and_name_their_refusals() -> Outcome {
    let scheduler = scheduler()?;
    let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(InputInjectSettings {
        max_events: 3,
        ..InputInjectSettings::default()
    })];
    let (mut host, registry) = host_with_commands(&P_INPUT, &scheduler, &settings)?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    let mut gate = Gate::new(&registry)?;
    let listed: DeviceList = gate.result(ctx.world, "input.device.list", "{}")?;
    let second = listed.devices.get(1).ok_or("a second injected device")?;
    // A text of two pieces, each a whole keystroke, and a touch on the second device.
    let call = format!(
        r#"{{"events":[{{"kind":"text","code":0,"value":[0.0,0.0],"text":"{}"}},{{"kind":"touch","code":1,"value":[3.0,4.0],"phase":"start","pressure":0.5,"device":"{}"}}]}}"#,
        "é".repeat(20),
        second.id
    );
    let simulated: SimulateResult = gate.result(ctx.world, "input.event.simulate", &call)?;
    assert_eq!(simulated.accepted, 3);
    // Each refusal by its name, nothing written.
    let long = format!(
        r#"{{"events":[{{"kind":"text","code":0,"value":[0.0,0.0],"text":"{}"}}]}}"#,
        "é".repeat(80)
    );
    for (call, code) in [
        (long.as_str(), codes::TEXT_TOO_LONG),
        (
            r#"{"events":[{"kind":"touch","code":1,"value":[0.0,0.0]}]}"#,
            codes::MISSING_ARGUMENT,
        ),
        (
            r#"{"events":[{"kind":"text","code":0,"value":[0.0,0.0]}]}"#,
            codes::MISSING_ARGUMENT,
        ),
        // An empty text is no keystroke: refused before it is cut.
        (
            r#"{"events":[{"kind":"text","code":0,"value":[0.0,0.0],"text":""}]}"#,
            codes::MISSING_ARGUMENT,
        ),
        (
            r#"{"events":[{"kind":"attach","code":0,"value":[0.0,0.0]}]}"#,
            codes::KIND_NOT_INJECTABLE,
        ),
        (
            r#"{"events":[{"kind":"key","code":1,"value":[1.0,0.0],"device":"99v1"}]}"#,
            codes::UNKNOWN_DEVICE,
        ),
    ] {
        assert_eq!(
            gate.refusal(ctx.world, "input.event.simulate", call)?,
            code.as_str(),
            "{call}"
        );
    }
    // A call of two faults: the first met is said. The events of the call are counted
    // before any is checked; then, event by event, its own refusals, and the pieces so far.
    let key = r#"{"kind":"key","code":1,"value":[1.0,0.0]}"#;
    let past = r#"{"kind":"key","code":600,"value":[1.0,0.0]}"#;
    let stale = r#"{"kind":"key","code":1,"value":[1.0,0.0],"device":"99v1"}"#;
    let long_text = format!(
        r#"{{"kind":"text","code":0,"value":[0.0,0.0],"text":"{}"}}"#,
        "é".repeat(80)
    );
    let two_pieces = format!(
        r#"{{"kind":"text","code":0,"value":[0.0,0.0],"text":"{}"}}"#,
        "é".repeat(20)
    );
    for (events, code) in [
        (
            [key, past, key, key].join(","),
            t3dd_command::codes::LIMIT_EXCEEDED,
        ),
        ([stale, long_text.as_str()].join(","), codes::UNKNOWN_DEVICE),
        ([long_text.as_str(), stale].join(","), codes::TEXT_TOO_LONG),
        (
            [two_pieces.as_str(), two_pieces.as_str(), past].join(","),
            t3dd_command::codes::LIMIT_EXCEEDED,
        ),
    ] {
        let call = format!(r#"{{"events":[{events}]}}"#);
        assert_eq!(
            gate.refusal(ctx.world, "input.event.simulate", &call)?,
            code.as_str(),
            "{call}"
        );
    }
    // A text too long says both its causes: the pieces of a call, the bytes of one piece.
    let said = gate
        .refused(ctx.world, "input.event.simulate", &long)?
        .message
        .to_string();
    for cause in ["input.inject.max_events", "TEXT_PIECE_BYTES"] {
        assert!(said.contains(cause), "{said}");
    }
    // The longest identifier a handle writes passes the schema, and names no device; one byte
    // more is refused by the registry, before the command.
    let longest = format!("{max}v{max}", max = u32::MAX);
    assert_eq!(
        longest.len(),
        usize::try_from(crate::commands::DEVICE_ARG_MAX_BYTES)?
    );
    let past = format!("{longest}0");
    for (name, args, code) in [
        (
            "input.device.get",
            r#"{"id":"99v1"}"#.to_owned(),
            codes::UNKNOWN_DEVICE,
        ),
        (
            "input.state.get",
            r#"{"device":"99v1"}"#.to_owned(),
            codes::UNKNOWN_DEVICE,
        ),
        (
            "input.device.get",
            format!(r#"{{"id":"{longest}"}}"#),
            codes::UNKNOWN_DEVICE,
        ),
        (
            "input.device.get",
            format!(r#"{{"id":"{past}"}}"#),
            t3dd_command::codes::INVALID_ARGUMENTS,
        ),
        (
            "input.state.get",
            format!(r#"{{"device":"{past}"}}"#),
            t3dd_command::codes::INVALID_ARGUMENTS,
        ),
        (
            "input.event.simulate",
            format!(
                r#"{{"events":[{{"kind":"key","code":1,"value":[1.0,0.0],"device":"{past}"}}]}}"#
            ),
            t3dd_command::codes::INVALID_ARGUMENTS,
        ),
    ] {
        assert_eq!(
            gate.refusal(ctx.world, name, &args)?,
            code.as_str(),
            "{args}"
        );
    }
    // What passed waits in the queue: the three events of the first call.
    let accepted = ctx
        .world
        .resource::<InputState>()?
        .shared
        .injections
        .accepted
        .load(core::sync::atomic::Ordering::Relaxed);
    assert_eq!(accepted, 3);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn rules_changed_in_operation_take_effect_at_the_service_point() -> Outcome {
    let defaults = Values {
        base: InputBaseSettings::default(),
        devices: InputDevicesSettings::default(),
        touch: InputTouchSettings::default(),
        timestamp: InputTimestampSettings::default(),
        focus_loss: InputFocusLossSettings::default(),
        inject: InputInjectSettings::default(),
    };
    let sizes = defaults.ring_sizes()?;
    let shared = Arc::new(InputShared::new(
        defaults.shape()?,
        defaults.stamps(),
        defaults.focus(),
        sizes,
        0,
    ));
    let mut rings = InputRings::new(Arc::clone(&shared), sizes);
    let port = rings
        .open_injection(&[t3dd_collections::intern("injected-0")?])
        .ok_or("the injection opens")?
        .map_err(|error| format!("{error:?}"))?;
    let mut state = InputState {
        shared,
        port,
        clock: MonotonicClock::start(),
        read_retries: defaults.base.read_retries,
        max_events: defaults.inject.max_events,
        os_timestamp: defaults.base.os_timestamp,
        max_skew_ms: defaults.timestamp.max_skew_ms,
        focus: defaults.focus(),
        kit_paths: Box::new([]),
    };
    let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
    let mut raw = rings.open_producer(ProducerKind::Raw).ok_or("open")?;
    let keyboard = raw
        .attach(
            DeviceKind::Keyboard,
            InputPath::RawInput,
            t3dd_collections::intern("keyboard")?,
            NO_WINDOW,
            EventTime::received(t3dd_base::Nanos(1)),
        )
        .map_err(|refusal| format!("{refusal:?}"))?;
    // Every rule changed at once, as the service point gives them.
    apply(
        &mut state,
        &InputBaseSettings {
            os_timestamp: OsTimestamp::Reception,
            background: crate::settings::Background::Keep,
            read_retries: 9,
            ..InputBaseSettings::default()
        },
    );
    apply(&mut state, &InputFocusLossSettings { release: false });
    apply(
        &mut state,
        &InputInjectSettings {
            max_events: 7,
            ..InputInjectSettings::default()
        },
    );
    assert_eq!((state.read_retries, state.max_events), (9, 7));
    // The focus falls: with `keep`, presses are still written; without the release, nothing
    // is released.
    raw.front(
        keyboard,
        NO_WINDOW,
        InputKind::Key,
        2,
        true,
        EventTime::received(t3dd_base::Nanos(2)),
    );
    assert!(window.set_process_focus(false));
    assert_eq!(
        raw.focus_lost(NO_WINDOW, EventTime::received(t3dd_base::Nanos(3)))
            .released,
        0
    );
    // `reception`: the system's time is not taken, even within the skew.
    let time = EventTime {
        received: t3dd_base::Nanos(10),
        system: Some(t3dd_base::Nanos(9)),
    };
    raw.front(keyboard, NO_WINDOW, InputKind::Key, 3, true, time);
    let mut seen = Vec::new();
    rings.drain(t3dd_base::Nanos(20), &mut |record| {
        if record.kind == InputKind::Key {
            seen.push((record.code, record.at_ns));
        }
    });
    assert_eq!(seen, [(2, 2), (3, 10)]);
    Ok(())
}

/// Fixed (structure): the service points a module switched off is served, without a cost.
const OFF_SERVICE_POINTS: usize = 1_000;

/// The producers the maker of the module switched off of the tests made.
static OFF_MADE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// A maker that counts what it makes.
struct CountingMaker;

impl InputProducerMaker for CountingMaker {
    fn make(&self) -> Box<dyn crate::producer::InputProducer> {
        OFF_MADE.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        Box::new(KitProducer)
    }

    fn path_name(&self) -> &'static str {
        "counted"
    }
}

static COUNTING_MAKER: CountingMaker = CountingMaker;
static STAYS_OFF: InputModule = InputModule::new(&[&COUNTING_MAKER]);
static P_STAYS_OFF: PresentModule = present("input", &[], &STAYS_OFF);

#[test]
fn input_off_costs_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let threads = scheduler.thread_list().len();
    // Not chosen: the module is not in the game; neither its state nor its commands exist.
    let clock = MonotonicClock::start();
    let mut absent = ModuleHost::declare(&[&P_WINDOW_ALONE], DIRECTORY, values(), clock)?;
    assert_eq!(absent.state_of("input"), None);
    let commands = empty_commands()?;
    prepare(&mut absent, &scheduler, &commands, &[], false)?;
    assert!(commands.find("input.status").is_none());
    // Chosen and switched off.
    let mut host = ModuleHost::declare(&[&P_STAYS_OFF], DIRECTORY, values(), clock)?;
    prepare(&mut host, &scheduler, &commands, &[], false)?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    let counted = allocation_counter::measure(|| {
        for _ in 0..OFF_SERVICE_POINTS {
            host.serve(&mut ctx, unbounded());
        }
    });
    // No allocation at its service points, no producer made, no thread, no ring nor state in
    // the world, no fact.
    assert_eq!(counted.count_total, 0);
    assert_eq!(host.state_of("input"), Some(ModuleState::Off));
    assert_eq!(OFF_MADE.load(core::sync::atomic::Ordering::Relaxed), 0);
    assert_eq!(scheduler.thread_list().len(), threads);
    assert!(ctx.world.resource::<InputState>().is_err());
    let mut published = FactSet::new();
    host.board().take_facts(&mut published);
    assert_eq!(published.len(), 0);
    scheduler.stop();
    Ok(())
}

/// A module of the tests alone in its game: no module `input` beside it.
static P_WINDOW_ALONE: PresentModule = present("window", &[], &ALONE);

/// A module that declares nothing and prepares nothing.
struct Alone;

impl ModuleDefinition for Alone {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Err(refusal(
            t3dd_module::codes::OFFER_ABSENT,
            "a module of the tests, never on",
        ))
    }
}

static ALONE: Alone = Alone;

/// A producer of the kit of the tests: it waits for the stop of its thread.
struct KitProducer;

impl crate::producer::InputProducer for KitProducer {
    fn run(&mut self, _out: &mut ProducerRing, stop: &t3dd_tasks::DedicatedContext) {
        while !stop.should_stop() {
            std::thread::yield_now();
        }
    }
}

/// The maker of the producer of the kit of the tests.
struct KitMaker;

impl InputProducerMaker for KitMaker {
    fn make(&self) -> Box<dyn crate::producer::InputProducer> {
        Box::new(KitProducer)
    }

    fn path_name(&self) -> &'static str {
        "console_pads"
    }
}

static KIT_MAKER: KitMaker = KitMaker;
static WITH_KIT: InputModule = InputModule::new(&[&KIT_MAKER]);
static P_WITH_KIT: PresentModule = present("input", &[], &WITH_KIT);
static TOO_MANY: [&dyn InputProducerMaker; PLATFORM_PRODUCERS_MOST + 1] =
    [&KIT_MAKER; PLATFORM_PRODUCERS_MOST + 1];
static WITH_TOO_MANY: InputModule = InputModule::new(&TOO_MANY);
static P_WITH_TOO_MANY: PresentModule = present("input", &[], &WITH_TOO_MANY);

/// Fixed (structure): the looks a test gives a thread to end. Only a thread that never ends
/// reaches it: a slow machine does not change the result.
const LOOKS: u64 = 100_000_000;

#[test]
fn the_producers_of_a_kit_run_on_their_threads_and_stop_with_the_module() -> Outcome {
    let scheduler = scheduler()?;
    let threads = scheduler.thread_list().len();
    let (mut host, registry) = host_with_commands(&P_WITH_KIT, &scheduler, &[])?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    // Its thread runs, its ring is open, and its path is named as the kit names it.
    assert_eq!(scheduler.thread_list().len(), threads + 1);
    let mut gate = Gate::new(&registry)?;
    let status: InputStatus = gate.result(ctx.world, "input.status", "{}")?;
    let kit = status
        .producers
        .iter()
        .find(|producer| producer.producer == "platform-0")
        .ok_or("the producer of the kit")?;
    assert!(kit.open);
    assert_eq!(kit.path, "console_pads");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    // Its thread is asked to stop with the module, and ends.
    let mut looks = 0;
    while scheduler.thread_list().len() > threads && looks < LOOKS {
        std::thread::yield_now();
        looks += 1;
    }
    assert_eq!(scheduler.thread_list().len(), threads);
    // A host that gives more producers than a byte numbers is refused by name.
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_WITH_TOO_MANY], DIRECTORY, values(), clock)?;
    let refused = prepare(&mut host, &scheduler, &registry, &[], true)
        .err()
        .ok_or("a host of too many producers of a kit passes")?;
    // The host names the code of the module, cut to the room of its message.
    let said = refused.message.to_string();
    assert!(said.contains("input.too_many_platform"), "{said}");
    // No thread of a producer was started.
    assert_eq!(scheduler.thread_list().len(), threads);
    scheduler.stop();
    Ok(())
}
