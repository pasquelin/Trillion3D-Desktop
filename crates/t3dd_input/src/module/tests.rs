//! The tests of the module `input`, run by the host of the modules as a game runs it: declared,
//! prepared in the background on a scheduler, installed in a world, served, stopped.

use core::any::{Any, TypeId};
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, PoisonError};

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
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    EntryValue, FactSet, ReplyOutcome, SettingSetValue, SettingTarget, SettingValue,
    SettingsBuilder, SettingsEntry, Source, WriteRequest,
};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig};

use super::*;
use crate::commands::inject::{SimulateArgs, SimulateResult, SimulatedEvent};
use crate::commands::status::{DeviceDetail, DeviceList, InputStatus, StateList};
use crate::commands::{INPUT_RESOURCES, Words};
use crate::devices::{AttachedDevice, DeviceKind, InputPath};
use crate::record::{InputKind, NO_WINDOW};
use crate::ring::{EventTime, ProducerRing, Written};
use crate::settings::RING_RECORDS_LEAST;
use crate::test_support::{LOOKS, Outcome, given_machine};
use t3dd_command::CommandError;

/// The track of the tests.
const TRACK: TrackId = TrackId::from_raw(0);

/// The directory of the tests: no module beyond those present.
static DIRECTORY: &[KnownModule] = &[];

/// Fixed (structure): the dedicated threads the scheduler of the tests holds at once, far more
/// than a test starts.
const DEDICATED_THREADS: usize = 8;

/// A refusal of a module of the tests, about `what`, with `code`.
fn refusal(code: t3dd_base::ErrorCode, what: &'static str) -> EngineError {
    EngineError::new(
        code,
        t3dd_base::message!("a module of the tests refused: {what}", what = what),
    )
}

/// The values of the host of the tests.
fn values() -> ModuleHostValues {
    ModuleHostValues {
        history_records: NonZeroUsize::MIN.saturating_add(255),
        install_budget_fraction: 0.25,
        prepare_warn: NanoDuration(100_000_000),
        max_dedicated_threads: DEDICATED_THREADS,
        // The defaults of `module.switch_requests_per_module`, `module.switch_outcomes_kept`
        // and `module.blocked_reasons_kept`.
        switch_requests_per_module: 4,
        switch_outcomes_kept: NonZeroUsize::MIN.saturating_add(1023),
        blocked_reasons_kept: 1024,
    }
}

/// The entry of the generated list for `module`, named `name`, requiring `requires`.
const fn present(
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
static P_INPUT: PresentModule = present("input", &[], &MODULE);

/// A scheduler of two workers of frame and one of service, on a machine given rather than
/// read.
fn scheduler() -> Outcome<Scheduler> {
    let topology = given_machine(4)?;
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
fn new_world(types: TypeRegistry) -> Outcome<World> {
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
fn host_facts() -> HostFacts {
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

/// The frozen registry of the commands the modules of `host` declare, the board of the host
/// published with it, as the facade builds it.
fn commands_of(host: &ModuleHost) -> Outcome<Arc<Registry>> {
    let values = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &values, host_facts());
    for (_, declared) in host.declarations() {
        for set in declared.command_sets() {
            builder.add_set(set)?;
        }
    }
    builder.publish(Box::new(host.board()))?;
    Ok(Arc::new(builder.freeze()?))
}

/// Prepares `host` on `scheduler`, each preparation reading `commands`, `settings` and the clock
/// of the engine `clock`, the one of the host; the modules `on` names start on.
fn prepare(
    host: &mut ModuleHost,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    settings: &[Box<dyn SettingSetValue>],
    (on, clock): (&dyn Fn(ModuleName) -> bool, MonotonicClock),
) -> Result<(), EngineError> {
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        on,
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
fn unbounded() -> ServeLent<'static> {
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
fn install(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> Outcome {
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
fn types_of(host: &ModuleHost) -> TypeRegistry {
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
    let threads = scheduler.thread_list().len();
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_INPUT, &P_WINDOW], DIRECTORY, values(), clock)?;
    let commands = commands_of(&host)?;
    prepare(&mut host, &scheduler, &commands, &[], (&|_| true, clock))?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    // The witness wrote on the ring of the window: it was offered open, of the producer
    // `Window`.
    assert_eq!(host.board().state_of("input"), Some(ModuleState::On));
    assert_eq!(host.board().state_of("window"), Some(ModuleState::On));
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
    assert_eq!(host.board().state_of("input"), Some(ModuleState::Off));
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
struct Gate {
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
    fn new(registry: &Arc<Registry>) -> Outcome<Self> {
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
    fn run(&mut self, world: &mut World, name: &str, args: &str) -> Outcome<Envelope> {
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
    fn result<T: t3dd_reflect::Reflect + Clone>(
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
    fn refusal(&mut self, world: &mut World, name: &str, args: &str) -> Outcome<String> {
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
fn host_with_commands(
    present: &'static PresentModule,
    scheduler: &Scheduler,
    settings: &[Box<dyn SettingSetValue>],
) -> Outcome<(ModuleHost, Arc<Registry>)> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[present], DIRECTORY, values(), clock)?;
    let registry = commands_of(&host)?;
    prepare(
        &mut host,
        scheduler,
        &registry,
        settings,
        (&|_| true, clock),
    )?;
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
    // Every producer, the door of the injection open; no module takes the ring of the window:
    // it stays closed.
    let status: InputStatus = gate.result(ctx.world, "input.status", "{}")?;
    let open: Vec<&str> = status
        .producers
        .iter()
        .filter(|producer| producer.open)
        .map(|producer| producer.producer.as_str())
        .collect();
    assert_eq!(open, ["injection"]);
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
    // A device the second event names, which the table does not hold: its rank and its
    // identifier, as every refusal of an event of the call.
    let said = gate
        .refused(
            ctx.world,
            "input.event.simulate",
            &format!(r#"{{"events":[{key},{stale}]}}"#),
        )?
        .message
        .to_string();
    for cause in ["the event 1 of the call", "the device 99v1"] {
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
        .load(Ordering::Relaxed);
    assert_eq!(accepted, 3);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The place where a lender leaves the ring of the window it took, for its test to write on as
/// the module `window` does: one per test, so that two tests run at once never take each
/// other's ring.
type LentWindow = Mutex<Option<OfferLease>>;

/// A module that requires `input`, takes the ring of the window and lends it to its test,
/// through `lent`.
struct WindowLender {
    lent: &'static LentWindow,
}

impl ModuleDefinition for WindowLender {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.takes("input", WINDOW_RING);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let lease = context.take_offer("input", WINDOW_RING)?;
        *self.lent.lock().unwrap_or_else(PoisonError::into_inner) = Some(lease);
        Ok(Box::new(Lent))
    }
}

/// The lender prepared or running: the test holds the ring.
struct Lent;

impl PreparedModule for Lent {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Lent {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static LENT_TO_RULES: LentWindow = Mutex::new(None);
static RULES_LENDER: WindowLender = WindowLender {
    lent: &LENT_TO_RULES,
};
static P_RULES_LENDER: PresentModule = present("window", &["input"], &RULES_LENDER);

static LENT_TO_BACKGROUND: LentWindow = Mutex::new(None);
static BACKGROUND_LENDER: WindowLender = WindowLender {
    lent: &LENT_TO_BACKGROUND,
};
static P_BACKGROUND_LENDER: PresentModule = present("window", &["input"], &BACKGROUND_LENDER);

/// A tool that runs the module and the lender `lender`, the settings of the module in its
/// world.
struct WithWindow {
    scheduler: Scheduler,
    host: ModuleHost,
    commands: Arc<Registry>,
    service: SettingsService,
    world: World,
    /// The ring of the window the lender took.
    lease: OfferLease,
}

/// Prepares and installs the module and `lender`, which leaves the ring of the window in
/// `lent`.
fn running_with_window(lender: &'static PresentModule, lent: &LentWindow) -> Outcome<WithWindow> {
    running_with_window_of(&P_INPUT, lender, lent, &[])
}

/// Prepares and installs `input`, the module `input` or a module of the tests over it, and
/// `lender`, which leaves the ring of the window in `lent`, the preparation of `input` reading
/// `settings`.
fn running_with_window_of(
    input: &'static PresentModule,
    lender: &'static PresentModule,
    lent: &LentWindow,
    settings: &[Box<dyn SettingSetValue>],
) -> Outcome<WithWindow> {
    let scheduler = scheduler()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[input, lender], DIRECTORY, values(), clock)?;
    let commands = commands_of(&host)?;
    prepare(
        &mut host,
        &scheduler,
        &commands,
        settings,
        (&|_| true, clock),
    )?;
    let mut service = input_settings()?;
    let mut world = new_world(types_of(&host))?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    let lease = lent
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the ring of the window lent")?;
    Ok(WithWindow {
        scheduler,
        host,
        commands,
        service,
        world,
        lease,
    })
}

/// Fixed (structure): the source of calls the settings service of the tests keeps for its
/// saves, which no test makes.
const SAVES_SOURCE: u32 = 7;

/// Fixed (structure): the invocation of the writes of settings of the tests, which no command
/// makes.
const WRITE_INVOCATION: u64 = 1;

/// The settings service of a tool, its registry holding the sets of the module, frozen.
fn input_settings() -> Outcome<SettingsService> {
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Tool, HostProfile::Headless);
    for set in SETTING_SETS {
        builder.add_set(ModuleName("input"), set)?;
    }
    let (registry, _) = builder.freeze()?;
    let compiler = registry.profile_compiler();
    Ok(SettingsService::new(
        registry,
        compiler,
        CallSource::interface(SAVES_SOURCE).id(),
    ))
}

/// Writes `value` to the setting `name` from the session in a pass of `service`, then gives
/// the pass to a service point of `host`, as node S3 takes it: the sets of the module it told.
fn change(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
    commands: &Registry,
    (name, value): (&str, SettingValue),
) -> Outcome<u32> {
    let written = service.apply(
        WRITE_INVOCATION,
        SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from(name)),
            value: EntryValue::Value(value),
            source: Source::Session,
            dry_run: false,
        }),
    );
    if !matches!(written, ReplyOutcome::Written(Ok(_))) {
        return Err(format!("{name}: {written:?}").into());
    }
    service.close_pass(commands);
    let report = host.serve(
        ctx,
        ServeLent {
            settings: Some(service),
            budget: None,
        },
    );
    Ok(report.settings_told)
}

/// The line of the producer `name`, as `input.status` says it.
fn producer_line(
    state: &InputState,
    name: &str,
) -> Outcome<crate::commands::status::ProducerStatusLine> {
    state
        .status()
        .producers
        .into_iter()
        .find(|producer| producer.producer == name)
        .ok_or_else(|| format!("the producer {name} in input.status").into())
}

/// The times of the system the ring of the window refused, as `input.status` says them.
fn window_stamps_rejected(world: &World) -> Outcome<u64> {
    Ok(producer_line(&*world.resource::<InputState>()?, "window")?.stamp_rejected)
}

/// Fixed (structure): how much earlier than its receipt the tests date a time of the system,
/// in nanoseconds: within the default of `input.timestamp.max_skew_ms`, past the 1 ms the test
/// writes.
const EARLY_NS: u64 = 2_000_000;

/// A time received at `at` nanoseconds that the system dated `EARLY_NS` earlier.
fn early(at: u64) -> EventTime {
    EventTime {
        received: t3dd_base::Nanos(at),
        system: Some(t3dd_base::Nanos(at - EARLY_NS)),
    }
}

#[test]
fn rules_changed_in_operation_take_effect_at_the_service_point() -> Outcome {
    let WithWindow {
        scheduler,
        mut host,
        commands,
        mut service,
        mut world,
        mut lease,
    } = running_with_window(&P_RULES_LENDER, &LENT_TO_RULES)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let window = lease
        .value_mut()
        .downcast_mut::<ProducerRing>()
        .ok_or("the ring of the window")?;
    let keyboard = attach_to_window(window, DeviceKind::Keyboard, "keyboard", 1)?;
    // By default, the time of the system is taken within the skew.
    window.front(
        keyboard,
        NO_WINDOW,
        InputKind::Key,
        2,
        true,
        early(10_000_000),
    );
    assert_eq!(window_stamps_rejected(ctx.world)?, 0);
    // `input.timestamp.max_skew_ms` changed alone: the same time is refused, so the time of
    // the system is still read, and by the new skew.
    let skew = ("input.timestamp.max_skew_ms", SettingValue::Unsigned(1));
    assert_eq!(
        change(&mut host, &mut ctx, &mut service, &commands, skew)?,
        1
    );
    window.front(
        keyboard,
        NO_WINDOW,
        InputKind::Key,
        3,
        true,
        early(20_000_000),
    );
    assert_eq!(window_stamps_rejected(ctx.world)?, 1);
    // Every other rule, each by its service point.
    for written in [
        ("input.os_timestamp", SettingValue::Choice(1)),
        ("input.background", SettingValue::Choice(1)),
        ("input.read_retries", SettingValue::Unsigned(9)),
        ("input.focus_loss.release", SettingValue::Bool(false)),
        ("input.inject.max_events", SettingValue::Unsigned(7)),
        ("input.inject.time_window_ms", SettingValue::Unsigned(2_000)),
        ("input.inject.max_motion", SettingValue::Unsigned(500)),
    ] {
        assert_eq!(
            change(&mut host, &mut ctx, &mut service, &commands, written)?,
            1
        );
    }
    {
        let state = ctx.world.resource::<InputState>()?;
        assert_eq!(
            (
                state.read_retries,
                state.max_events,
                state.time_window_ms,
                state.max_motion
            ),
            (9, 7, 2_000, 500)
        );
        assert!(state.status().producers.iter().all(
            |producer| producer.producer == "injection" || producer.time_source == "reception"
        ));
        // A motion at the bound before, lowered since, is refused: no clock read.
        let before = f64::from(InputInjectSettings::default().max_motion);
        let refused = inject(&state, vec![simulated("relative", 0, [before, 0.0], None)])
            .err()
            .map(|refused| refused.code());
        assert_eq!(refused, Some(codes::VALUE_OUT_OF_RANGE));
    }
    // `reception`: the time of the system is not read, so none is refused.
    window.front(
        keyboard,
        NO_WINDOW,
        InputKind::Key,
        4,
        true,
        early(30_000_000),
    );
    assert_eq!(window_stamps_rejected(ctx.world)?, 1);
    // The focus falls: with `keep`, the producers are still told to write presses (with
    // `ignore`, the focus gone, they would be told not to); without the release, nothing held
    // is released.
    assert!(window.set_process_focus(false));
    assert_eq!(
        window
            .focus_lost(NO_WINDOW, EventTime::received(t3dd_base::Nanos(40_000_000)))
            .released,
        0
    );
    drop(lease);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn background_keep_writes_presses_after_focus_loss() -> Outcome {
    let WithWindow {
        scheduler,
        mut host,
        commands,
        mut service,
        mut world,
        mut lease,
    } = running_with_window(&P_BACKGROUND_LENDER, &LENT_TO_BACKGROUND)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let window = lease
        .value_mut()
        .downcast_mut::<ProducerRing>()
        .ok_or("the ring of the window")?;
    // The ring stops no press: it tells the producers, by the word they read, whether to write
    // them. With `ignore`, by default, the word follows the focus.
    assert!(!window.set_process_focus(false));
    assert!(!window.accepts_presses());
    // `keep`, by its service point: the word stays true without the focus.
    let keep = ("input.background", SettingValue::Choice(1));
    assert_eq!(
        change(&mut host, &mut ctx, &mut service, &commands, keep)?,
        1
    );
    assert!(window.accepts_presses());
    assert!(window.set_process_focus(false));
    // Back to `ignore`, still without the focus: false again.
    let ignore = ("input.background", SettingValue::Choice(0));
    assert_eq!(
        change(&mut host, &mut ctx, &mut service, &commands, ignore)?,
        1
    );
    assert!(!window.accepts_presses());
    assert!(!window.set_process_focus(false));
    drop(lease);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// Fixed (structure): the service points a module switched off is served, without a cost.
const OFF_SERVICE_POINTS: usize = 1_000;

/// The producers the maker of the module switched off of the tests made.
static OFF_MADE: AtomicUsize = AtomicUsize::new(0);

/// A maker that counts what it makes.
struct CountingMaker;

impl InputProducerMaker for CountingMaker {
    fn make(&self) -> Box<dyn crate::producer::InputProducer> {
        OFF_MADE.fetch_add(1, Ordering::Relaxed);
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
    assert_eq!(absent.board().state_of("input"), None);
    let commands = commands_of(&absent)?;
    prepare(&mut absent, &scheduler, &commands, &[], (&|_| false, clock))?;
    assert!(commands.find("input.status").is_none());
    // Chosen and switched off: its commands are declared all the same.
    let mut host = ModuleHost::declare(&[&P_STAYS_OFF], DIRECTORY, values(), clock)?;
    let commands = commands_of(&host)?;
    assert!(commands.find("input.status").is_some());
    prepare(&mut host, &scheduler, &commands, &[], (&|_| false, clock))?;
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
    assert_eq!(host.board().state_of("input"), Some(ModuleState::Off));
    assert_eq!(OFF_MADE.load(Ordering::Relaxed), 0);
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
    let refused = prepare(&mut host, &scheduler, &registry, &[], (&|_| true, clock))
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

/// What a refusal of the preparation says: its text, its hint, and whether an argument of its
/// message was cut.
fn said_of(refused: &EngineError) -> (String, Option<&'static str>, bool) {
    let cut = refused.message.args().is_some_and(|args| {
        args.values().any(|value| {
            matches!(
                value,
                t3dd_base::ArgValue::Text {
                    truncated: true,
                    ..
                }
            )
        })
    });
    (
        refused.message.to_string(),
        refused.message.template().hint,
        cut,
    )
}

/// Whether the message of a refusal carries no argument: its whole text is fixed.
fn no_argument(refused: &EngineError) -> bool {
    refused.message.args().is_none_or(|args| args.is_empty())
}

#[test]
fn a_refusal_of_the_preparation_keeps_the_text_of_its_cause() {
    // The places all taken, as the scheduler gives them: the setting named, and the hint to
    // raise it.
    let thread = TaskError::TooManyThreads {
        places: "the dedicated threads (`task.max_dedicated_threads`)",
    };
    let refused = thread_refused(&thread);
    assert_eq!(refused.code, thread.code());
    let (said, hint, cut) = said_of(&refused);
    assert!(
        said.contains(
            "every place for the dedicated threads is taken (task.max_dedicated_threads)"
        ),
        "{said}"
    );
    assert!(hint.is_some_and(|hint| hint.contains("raise task.max_dedicated_threads")));
    assert!(!cut, "{said}");
    // A thread the system refused, and a scheduler that stops: their own cause, no setting to
    // raise.
    for (thread, cause) in [
        (
            TaskError::ThreadSpawnFailed {
                reason: "the system refused a new thread",
            },
            "the system or the provider refused a new thread: the system refused a new thread",
        ),
        (TaskError::Stopping, "the scheduler refused it"),
    ] {
        let refused = thread_refused(&thread);
        assert_eq!(refused.code, thread.code());
        let (said, hint, cut) = said_of(&refused);
        assert!(said.contains(cause), "{said}");
        assert_eq!(hint, None, "{said}");
        assert!(!cut, "{said}");
    }
    let name = NameError::TableFull;
    let refused = unnamed(&name);
    assert_eq!(refused.code, name.code());
    let (said, _, cut) = said_of(&refused);
    assert!(said.contains("every 32-bit name number is taken"), "{said}");
    assert!(!cut, "{said}");
    // The injected devices: the table named only when it is full.
    let (said, hint, _) = said_of(&not_attached(InputError::DeviceTableFull));
    assert!(
        said.contains("the table of the devices has no slot"),
        "{said}"
    );
    assert!(hint.is_some());
    let (said, hint, _) = said_of(&not_attached(InputError::UnknownDevice));
    assert!(!said.contains("table"), "{said}");
    assert_eq!(hint, None);
    // The state the world refuses at the installation: the code of the world kept, the cause
    // whole in the fixed text, the hint only for a type the world does not know.
    for (error, cause, hinted) in [
        (
            EcsError::UnknownType,
            "the world does not know its type",
            true,
        ),
        (EcsError::Busy, "its place is borrowed", false),
        (
            EcsError::Full,
            "the world refused it; its code says why",
            false,
        ),
    ] {
        let refused = not_in_world(&error);
        assert_eq!(refused.code, error.code());
        let (said, hint, cut) = said_of(&refused);
        assert!(said.contains(cause), "{said}");
        assert_eq!(hint.is_some(), hinted, "{said}");
        assert!(!cut, "{said}");
        assert!(no_argument(&refused), "{said}");
    }
    // Settings that give no size, and what is opened twice: named in the fixed text, never in
    // an argument.
    for (refused, named) in [
        (
            out_of_bounds(Unsized::Rings),
            "input.ring_records and input.touch.max_points",
        ),
        (
            out_of_bounds(Unsized::Slots),
            "input.devices.max and input.inject.devices",
        ),
        (
            open_twice(OpenedOnce::InjectionDoor),
            "the door of the injection",
        ),
        (open_twice(OpenedOnce::WindowRing), "the ring of the window"),
        (
            open_twice(OpenedOnce::KitRing),
            "the ring of a producer of the kit",
        ),
    ] {
        let said = refused.message.to_string();
        assert!(said.contains(named), "{said}");
        assert!(no_argument(&refused), "{said}");
    }
}

/// The module of the game, prepared with `settings`, installed in a world, and the gate of its
/// commands; the scheduler it was prepared on.
fn running_with(
    settings: &[Box<dyn SettingSetValue>],
) -> Outcome<(Scheduler, ModuleHost, World, Gate)> {
    let scheduler = scheduler()?;
    let (mut host, registry) = host_with_commands(&P_INPUT, &scheduler, settings)?;
    let mut world = new_world(types_of(&host))?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install(&mut host, &mut ctx)?;
    let gate = Gate::new(&registry)?;
    Ok((scheduler, host, world, gate))
}

/// A call of `keys` presses of the keys 1, 2…
fn presses(keys: u16) -> String {
    let events: Vec<String> = (1..=keys)
        .map(|code| format!(r#"{{"kind":"key","code":{code},"value":[1.0,0.0]}}"#))
        .collect();
    format!(r#"{{"events":[{}]}}"#, events.join(","))
}

#[test]
fn a_full_queue_says_what_passed_and_warns() -> Outcome {
    let settings: Vec<Box<dyn SettingSetValue>> = vec![
        Box::new(InputBaseSettings {
            ring_records: Some(4),
            ..InputBaseSettings::default()
        }),
        Box::new(InputInjectSettings {
            max_events: 6,
            ..InputInjectSettings::default()
        }),
    ];
    let (scheduler, mut host, mut world, mut gate) = running_with(&settings)?;
    // Six events into a queue of four places: the first four pass, said with the warning.
    let envelope = gate.run(&mut world, "input.event.simulate", &presses(6))?;
    assert_eq!(envelope.status, Status::Done);
    assert!(envelope.warnings.codes().contains(&codes::RING_FULL));
    let result = envelope
        .result_as::<SimulateResult>()
        .ok_or("the result of the call")?;
    assert_eq!(result.accepted, 4);
    assert_eq!(result.injections.len(), 4);
    // The queue still full: nothing passes, the answer is unchanged, with the same warning.
    let envelope = gate.run(&mut world, "input.event.simulate", &presses(1))?;
    assert_eq!(envelope.status, Status::Unchanged);
    assert!(envelope.warnings.codes().contains(&codes::RING_FULL));
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn preparation_reads_the_inject_settings() -> Outcome {
    let given = InputInjectSettings {
        max_events: 6,
        time_window_ms: 2_000,
        max_motion: 500,
        ..InputInjectSettings::default()
    };
    let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(given.clone())];
    let (scheduler, mut host, mut world, _gate) = running_with(&settings)?;
    {
        let state = world.resource::<InputState>()?;
        assert_eq!(
            (state.max_events, state.time_window_ms, state.max_motion),
            (given.max_events, given.time_window_ms, given.max_motion)
        );
    }
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn a_text_past_the_bound_is_refused_before_its_pieces_are_made() -> Outcome {
    let (_rings, state) = state_over(
        RING_RECORDS_LEAST,
        InputInjectSettings {
            max_events: 3,
            ..InputInjectSettings::default()
        },
    )?;
    // Five pieces where the call takes three.
    let args = SimulateArgs {
        events: vec![SimulatedEvent {
            kind: "text".to_owned(),
            text: Some("é".repeat(80)),
            ..SimulatedEvent::default()
        }],
    };
    let mut refused = None;
    let counted = allocation_counter::measure(|| {
        refused = state.check(&args).err().map(|error| error.code());
    });
    assert_eq!(refused, Some(codes::TEXT_TOO_LONG));
    // The room of the events of the call, and no piece made.
    assert_eq!(counted.count_total, 1, "{counted:?}");
    Ok(())
}

/// The state of the commands over rings of `records` records, as the preparation makes it from
/// the settings `inject`, the others at their defaults, and the reading side of its rings, for
/// a trial that plays the boundary itself.
fn state_over(records: u32, inject: InputInjectSettings) -> Outcome<(InputRings, InputState)> {
    let values = Values {
        base: InputBaseSettings {
            ring_records: Some(records),
            ..InputBaseSettings::default()
        },
        devices: InputDevicesSettings::default(),
        touch: InputTouchSettings::default(),
        timestamp: InputTimestampSettings::default(),
        focus_loss: InputFocusLossSettings::default(),
        inject,
    };
    let sizes = values.ring_sizes()?;
    let shared = Arc::new(InputShared::new(
        values.shape()?,
        values.stamps(),
        values.focus(),
        sizes,
        0,
    ));
    let mut rings = InputRings::new(Arc::clone(&shared), sizes);
    let port = rings
        .open_injection(&[t3dd_collections::intern("injected-0")?])
        .ok_or("the injection opens")?
        .map_err(|error| format!("{error:?}"))?;
    let state = InputState {
        shared,
        port,
        clock: MonotonicClock::start(),
        read_retries: values.base.read_retries,
        max_events: values.inject.max_events,
        time_window_ms: values.inject.time_window_ms,
        max_motion: values.inject.max_motion,
        kit_paths: Box::new([]),
    };
    Ok((rings, state))
}

/// An event of `kind` on `code` with `value`, dated `at_ns` when given.
fn simulated(kind: &str, code: u16, value: [f64; 2], at_ns: Option<u64>) -> SimulatedEvent {
    SimulatedEvent {
        kind: kind.to_owned(),
        code,
        value,
        at_ns,
        ..SimulatedEvent::default()
    }
}

/// Injects `events` through the state, as the command does: the answer, whether the queue
/// filled, or the refusal.
fn inject(
    state: &InputState,
    events: Vec<SimulatedEvent>,
) -> Result<(SimulateResult, bool), CommandError> {
    let mut result = SimulateResult::default();
    let full = state.simulate(&SimulateArgs { events }, &mut result)?;
    Ok((result, full))
}

/// The codes of the records a boundary at `now` hands over.
fn handed(rings: &mut InputRings, now: u64) -> Vec<u16> {
    let mut seen = Vec::new();
    rings.drain(t3dd_base::Nanos(now), &mut |record| seen.push(record.code));
    seen
}

/// The status of the injection queue, as `input.status` says it.
fn injection_line(state: &InputState) -> Outcome<crate::commands::status::ProducerStatusLine> {
    producer_line(state, "injection")
}

#[test]
fn injected_time_outside_the_window_is_refused() -> Outcome {
    let window_ms = 1;
    let (mut rings, mut state) = state_over(
        RING_RECORDS_LEAST,
        InputInjectSettings {
            time_window_ms: window_ms,
            ..InputInjectSettings::default()
        },
    )?;
    let window = u64::from(window_ms) * t3dd_base::NS_PER_MS;
    // At the bound, a time passes; one nanosecond past, before or after, it is refused.
    let now = t3dd_base::Nanos(10 * window);
    assert!(!crate::commands::inject::outside_window(
        now.0 + window,
        now,
        window
    ));
    assert!(!crate::commands::inject::outside_window(
        now.0 - window,
        now,
        window
    ));
    assert!(crate::commands::inject::outside_window(
        now.0 + window + 1,
        now,
        window
    ));
    assert!(crate::commands::inject::outside_window(
        now.0 - window - 1,
        now,
        window
    ));
    // The clock of the trial past two windows, so that a date in microseconds lies outside.
    let mut looks = 0;
    while state.clock.now().0 <= 2 * window && looks < LOOKS {
        std::thread::yield_now();
        looks += 1;
    }
    let before = state.clock.now().0;
    assert!(before > 2 * window, "the clock of the trial moves");
    for at_ns in [
        u64::MAX,
        before / 1_000,
        before - window - t3dd_base::NS_PER_MS,
        before + window + t3dd_base::NS_PER_SECOND,
    ] {
        let refused = inject(&state, vec![simulated("key", 4, [1.0, 0.0], Some(at_ns))])
            .err()
            .ok_or_else(|| format!("{at_ns} passes"))?;
        assert_eq!(refused.code(), codes::TIME_OUT_OF_RANGE, "{at_ns}");
        // The message gives the acceptance of the call, on the clock of the engine.
        let said = refused.to_string();
        let after = state.clock.now().0;
        assert!(
            said.split(|letter: char| !letter.is_ascii_digit())
                .filter_map(|number| number.parse::<u64>().ok())
                .any(|number| (before..=after).contains(&number)),
            "{said}"
        );
        // Nothing written: neither the queue nor the slot.
        assert_eq!(state.shared.injection.len(), 0);
    }
    let slot = state.port.devices()[0].slot();
    assert!(!state.shared.board.is_held(slot, 4));
    // Within the window, ahead: it passes. The window widened to its default first, as the
    // module copies it at a service point, so that no delay of the trial carries the date out;
    // its exact bound is proved above, without the clock.
    state.time_window_ms = InputInjectSettings::default().time_window_ms;
    let ahead = state.clock.now().0 + u64::from(state.time_window_ms) * t3dd_base::NS_PER_MS;
    let (passed, _) = inject(&state, vec![simulated("key", 5, [1.0, 0.0], Some(ahead))])?;
    assert_eq!(passed.accepted, 1);
    // An event without a time after the refusals: the next boundary hands it over.
    inject(&state, vec![simulated("key", 6, [1.0, 0.0], None)])?;
    assert_eq!(handed(&mut rings, u64::MAX), [5, 6]);
    Ok(())
}

#[test]
fn injected_values_are_bounded() -> Outcome {
    let (mut rings, state) = state_over(RING_RECORDS_LEAST, InputInjectSettings::default())?;
    let most = f64::from(InputInjectSettings::default().max_motion);
    let slot = state.port.devices()[0].slot();
    let touch = |position: [f64; 2]| SimulatedEvent {
        phase: Some("start".to_owned()),
        ..simulated("touch", 0, position, None)
    };
    for event in [
        simulated("axis", 0, [1.5, 0.0], None),
        simulated("axis", 0, [1e300, 0.0], None),
        simulated("relative", 0, [most + 1.0, 0.0], None),
        simulated("wheel", 0, [0.0, -most - 1.0], None),
    ] {
        let refused = inject(&state, vec![event.clone()])
            .err()
            .ok_or_else(|| format!("{event:?} passes"))?;
        assert_eq!(refused.code(), codes::VALUE_OUT_OF_RANGE, "{event:?}");
    }
    // Nothing written: neither the queue nor the axis.
    assert_eq!(state.shared.injection.len(), 0);
    let mut axes = crate::board::AxisSnapshot::new(state.shared.board.shape().axes);
    state.shared.board.read_axes(slot, &mut axes, 0);
    assert_eq!(axes.values()[0], 0.0);
    // A touch only needs a finite position: JSON carries no other, so the check is tried on
    // its own.
    for position in [[f64::INFINITY, 0.0], [0.0, f64::NAN]] {
        assert!(!crate::commands::inject::value_fits(
            InputKind::Touch,
            position,
            InputInjectSettings::default().max_motion
        ));
    }
    // At their bounds, they pass; a touch far outside any window, as its record keeps it.
    let (passed, _) = inject(
        &state,
        vec![
            simulated("axis", 0, [1.0, 0.0], None),
            simulated("axis", 1, [-1.0, 0.0], None),
            simulated("relative", 0, [most, -most], None),
            touch([1e39, -1e39]),
        ],
    )?;
    assert_eq!(passed.accepted, 4);
    state.shared.board.read_axes(slot, &mut axes, 0);
    assert_eq!(&axes.values()[..2], [1.0, -1.0]);
    let mut touched = Vec::new();
    rings.drain(t3dd_base::Nanos(u64::MAX), &mut |record| {
        touched.extend(record.touch_value().map(|(_, position, _)| position));
    });
    assert_eq!(touched, [[1e39, -1e39]]);
    Ok(())
}

#[test]
fn status_tells_the_injection_queue() -> Outcome {
    let records = 16;
    let (mut rings, state) = state_over(
        records,
        InputInjectSettings {
            max_events: 32,
            ..InputInjectSettings::default()
        },
    )?;
    let capacity = u64::from(records);
    let keys = |codes: core::ops::RangeInclusive<u16>| -> Vec<SimulatedEvent> {
        codes
            .map(|code| simulated("key", code, [1.0, 0.0], None))
            .collect()
    };
    // Ten injections: the door open, ten accepted, ten places taken.
    let (first, full) = inject(&state, keys(1..=10))?;
    assert!(!full);
    let line = injection_line(&state)?;
    assert!(line.open);
    assert_eq!((line.pushed, line.free_slots), (10, capacity - 10));
    assert_eq!(line.time_source, "command");
    // Eight more where six places are left: two not taken, counted.
    let (second, full) = inject(&state, keys(11..=18))?;
    assert!(full);
    assert_eq!(second.accepted, 6);
    let line = injection_line(&state)?;
    assert_eq!((line.pushed, line.free_slots, line.overflowed), (16, 0, 2));
    // The counts of the producer of the injection are those of its line.
    let counts = state
        .shared
        .producer_status(crate::producer::ProducerKind::Injection);
    assert_eq!(
        (
            counts.open,
            counts.pushed,
            counts.free_slots,
            counts.overflowed
        ),
        (line.open, line.pushed, line.free_slots, line.overflowed)
    );
    // A step takes the queue: every place free again.
    assert_eq!(handed(&mut rings, u64::MAX).len(), 16);
    assert_eq!(injection_line(&state)?.free_slots, capacity);
    // The numbers the full queue left unused are a hole; a time earlier than the one before
    // it is raised, and counted by the boundary.
    let at = state.clock.now().0;
    let (third, _) = inject(
        &state,
        vec![
            simulated("key", 20, [1.0, 0.0], Some(at)),
            simulated("key", 21, [1.0, 0.0], Some(at.saturating_sub(1_000))),
        ],
    )?;
    let last_before = second.injections.last().copied().ok_or("a number")?;
    assert_eq!(third.injections.first().copied(), Some(last_before + 3));
    assert_eq!(first.injections.len(), 10);
    assert_eq!(injection_line(&state)?.time_raised, 0);
    assert_eq!(handed(&mut rings, u64::MAX), [20, 21]);
    assert_eq!(injection_line(&state)?.time_raised, 1);
    Ok(())
}

#[test]
fn text_argument_bound_reads_its_two_bounds() -> Outcome {
    // The bound is the product of the top of input.inject.max_events and of the bytes of a
    // piece: a longer text needs more pieces than any call injects.
    assert_eq!(
        u64::from(crate::commands::TEXT_ARG_MAX_BYTES),
        u64::from(crate::settings::INJECT_MAX_EVENTS_MOST)
            * u64::try_from(crate::record::TEXT_PIECE_BYTES)?
    );
    let (scheduler, mut host, mut world, mut gate) = running_with(&[])?;
    // The registry counts characters: one byte each here, so one more than the bound is
    // refused before the command.
    let call = |length: usize| {
        format!(
            r#"{{"events":[{{"kind":"text","code":0,"value":[0.0,0.0],"text":"{}"}}]}}"#,
            "a".repeat(length)
        )
    };
    let bound = usize::try_from(crate::commands::TEXT_ARG_MAX_BYTES)?;
    assert_eq!(
        gate.refusal(&mut world, "input.event.simulate", &call(bound + 1))?,
        t3dd_command::codes::INVALID_ARGUMENTS.as_str()
    );
    // At the bound, the schema lets it through, and the command refuses it by its length.
    assert_eq!(
        gate.refusal(&mut world, "input.event.simulate", &call(bound))?,
        codes::TEXT_TOO_LONG.as_str()
    );
    // An empty text is refused by the command, not by the schema.
    assert_eq!(
        gate.refusal(&mut world, "input.event.simulate", &call(0))?,
        codes::MISSING_ARGUMENT.as_str()
    );
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The reading side of the rings of the running module of one test, which its preparation left
/// there for the test to play the boundary: one per test, so that two tests run at once never
/// take each other's.
type RingsOut = Mutex<Option<InputRings>>;

/// The module `input` of the tests that play the boundary: the same module, whose preparation
/// leaves the reading side of its rings in `out`, the running module keeping an empty one.
struct InputGivingRings {
    out: &'static RingsOut,
}

impl ModuleDefinition for InputGivingRings {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        MODULE.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let mut prepared = MODULE.prepared(context)?;
        let unread = InputRings::new(
            Arc::clone(&prepared.state.shared),
            RingSizes {
                records: NonZeroUsize::MIN,
                touch_points: NonZeroU16::MIN,
            },
        );
        let rings = core::mem::replace(&mut prepared.rings, unread);
        *self.out.lock().unwrap_or_else(PoisonError::into_inner) = Some(rings);
        Ok(Box::new(prepared))
    }
}

/// The reading side of the rings the preparation left in `out`.
fn rings_left(out: &RingsOut) -> Outcome<InputRings> {
    out.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or_else(|| "the rings of the module left to the test".into())
}

/// The events of some topics of the registry of a test, heard from the moment of `Listener::of`.
struct Listener {
    topics: Vec<t3dd_command::TopicId>,
    sorter: t3dd_command::EventSorter,
    after: u64,
}

impl Listener {
    /// Subscribes to the topics `names` of `commands`, and takes its one sorter of events.
    fn of(commands: &Registry, names: &[&str]) -> Outcome<Self> {
        let topics = names
            .iter()
            .map(|name| commands.topic(name).ok_or(format!("no topic {name}")))
            .collect::<Result<Vec<_>, _>>()?;
        commands
            .subscribe(t3dd_command::SourceId::live(1), &topics)
            .ok_or("the subscription was refused")?;
        let sorter = commands.event_sorter().ok_or("the sorter was taken")?;
        Ok(Self {
            topics,
            sorter,
            after: 0,
        })
    }

    /// The events heard since the last call, in order: the rank of each topic among the names
    /// heard, and its words.
    fn said(&mut self, commands: &Registry) -> Vec<(usize, Words)> {
        commands.sort_events(&mut self.sorter);
        let read = commands.read_events(&self.topics, self.after, usize::MAX);
        self.after = read.last;
        read.events
            .iter()
            .filter_map(|event| {
                let rank = self
                    .topics
                    .iter()
                    .position(|topic| topic.0 == event.topic)?;
                Some((rank, event.payload))
            })
            .collect()
    }
}

/// Attaches a device of `kind` named `name` to the ring of the window, at `at`.
fn attach_to_window(
    window: &mut ProducerRing,
    kind: DeviceKind,
    name: &str,
    at: u64,
) -> Outcome<AttachedDevice> {
    window
        .attach(
            kind,
            InputPath::WindowEvents,
            t3dd_collections::intern(name)?,
            NO_WINDOW,
            EventTime::received(t3dd_base::Nanos(at)),
        )
        .map_err(|refusal| format!("{refusal:?}").into())
}

/// The words a device event says of `device`, of the producer of the window, at `at`.
fn window_device_words(device: AttachedDevice, at: u64, lost: bool) -> Words {
    let raw = device.raw();
    [
        u64::from(raw.index()),
        u64::from(raw.generation().get()),
        0,
        at,
        u64::from(lost),
        0,
    ]
}

/// The settings of the preparation of the tests that fill the ring of the window: its fewest
/// records, and the interval of the reports `interval_ms`.
fn small_rings(interval_ms: u32) -> Vec<Box<dyn SettingSetValue>> {
    vec![Box::new(InputBaseSettings {
        ring_records: Some(RING_RECORDS_LEAST),
        report_interval_ms: interval_ms,
        ..InputBaseSettings::default()
    })]
}

/// Fixed (structure): the most records a test writes to fill a ring of `RING_RECORDS_LEAST`
/// records, far more than it holds.
const FILL_MOST: u32 = 4 * RING_RECORDS_LEAST;

/// Presses and releases a key of `keyboard` on `ring`, at `at`, until a record does not fit,
/// then `more` records more, none of which fits: the records that did not fit, `1 + more`.
fn overflow(ring: &mut ProducerRing, keyboard: AttachedDevice, at: u64, more: u32) -> Outcome<u64> {
    let time = EventTime::received(t3dd_base::Nanos(at));
    let mut down = true;
    for _ in 0..FILL_MOST {
        if ring.front(keyboard, NO_WINDOW, InputKind::Key, 4, down, time) == Written::Overflowed {
            for _ in 0..more {
                down = !down;
                ring.front(keyboard, NO_WINDOW, InputKind::Key, 4, down, time);
            }
            return Ok(1 + u64::from(more));
        }
        down = !down;
    }
    Err("the ring of the window fills".into())
}

/// Plays the boundary on `rings` at `now`: the allocations it made.
fn boundary(rings: &mut InputRings, now: u64) -> u64 {
    allocation_counter::measure(|| {
        rings.drain(t3dd_base::Nanos(now), &mut |_| {});
    })
    .count_total
}

static LENT_TO_DEVICES: LentWindow = Mutex::new(None);
static DEVICES_LENDER: WindowLender = WindowLender {
    lent: &LENT_TO_DEVICES,
};
static P_DEVICES_LENDER: PresentModule = present("window", &["input"], &DEVICES_LENDER);
static DEVICES_RINGS: RingsOut = Mutex::new(None);
static DEVICES_INPUT: InputGivingRings = InputGivingRings {
    out: &DEVICES_RINGS,
};
static P_DEVICES_INPUT: PresentModule = present("input", &[], &DEVICES_INPUT);

#[test]
fn device_events_follow_attach_and_detach() -> Outcome {
    let WithWindow {
        scheduler,
        mut host,
        commands,
        mut world,
        mut lease,
        ..
    } = running_with_window_of(
        &P_DEVICES_INPUT,
        &P_DEVICES_LENDER,
        &LENT_TO_DEVICES,
        &small_rings(InputBaseSettings::default().report_interval_ms),
    )?;
    let mut rings = rings_left(&DEVICES_RINGS)?;
    let mut heard = Listener::of(&commands, &["input.device.added", "input.device.removed"])?;
    let window = lease
        .value_mut()
        .downcast_mut::<ProducerRing>()
        .ok_or("the ring of the window")?;
    // A keyboard attached: said when the boundary hands its attach over, not before; the
    // boundary allocates nothing.
    let keyboard = attach_to_window(window, DeviceKind::Keyboard, "keyboard", 10)?;
    assert!(heard.said(&commands).is_empty());
    assert_eq!(boundary(&mut rings, 20), 0);
    assert_eq!(
        heard.said(&commands),
        [(0, window_device_words(keyboard, 10, false))]
    );
    // Detached: said when the boundary confirms the detach by its record.
    window.detach(
        keyboard,
        InputKind::Key,
        EventTime::received(t3dd_base::Nanos(30)),
    );
    assert!(heard.said(&commands).is_empty());
    assert_eq!(boundary(&mut rings, 40), 0);
    assert_eq!(
        heard.said(&commands),
        [(1, window_device_words(keyboard, 30, false))]
    );
    // A mouse whose detach record does not fit the full ring: the boundary gives the detach
    // back itself, at its own instant, and says it was lost.
    let mouse = attach_to_window(window, DeviceKind::Mouse, "mouse", 50)?;
    // It takes the slot the confirmed detach of the keyboard freed, at its next generation.
    assert_eq!(mouse.slot(), keyboard.slot());
    assert_eq!(
        Some(mouse.raw().generation()),
        keyboard.raw().generation().checked_add(1)
    );
    assert_eq!(boundary(&mut rings, 60), 0);
    assert_eq!(
        heard.said(&commands),
        [(0, window_device_words(mouse, 50, false))]
    );
    overflow(window, mouse, 70, 0)?;
    let lost = window.detach(
        mouse,
        InputKind::Button,
        EventTime::received(t3dd_base::Nanos(80)),
    );
    assert_eq!(lost, Written::Overflowed);
    assert_eq!(boundary(&mut rings, 90), 0);
    assert_eq!(
        heard.said(&commands),
        [(1, window_device_words(mouse, 90, true))]
    );
    // The slot of the mouse is free: nothing more is said.
    assert_eq!(boundary(&mut rings, 100), 0);
    assert!(heard.said(&commands).is_empty());
    attach_lost_cases(window, &mut rings, &commands, &mut heard)?;
    drop(lease);
    drop(rings);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The attaches a full ring lost, in `device_events_follow_attach_and_detach`: each is said,
/// lost, at the instant of the boundary, and always before the detach of its device; first
/// when its detach is handed over before any resynchronisation, then at the resynchronisation.
fn attach_lost_cases(
    window: &mut ProducerRing,
    rings: &mut InputRings,
    commands: &Registry,
    heard: &mut Listener,
) -> Outcome {
    let keyboard = attach_to_window(window, DeviceKind::Keyboard, "keyboard", 110)?;
    assert_eq!(boundary(rings, 120), 0);
    assert_eq!(
        heard.said(commands),
        [(0, window_device_words(keyboard, 110, false))]
    );
    // A mouse whose attach does not fit the full ring, detached by its producer while the
    // boundary reads the ring (played here, on one thread, right after the boundary hands its
    // first record over): the detach takes the place the boundary just freed and is handed over
    // before the resynchronisation of the producer. The attach is said before it, lost, at the
    // instant of the boundary.
    overflow(window, keyboard, 130, 0)?;
    let mouse = attach_to_window(window, DeviceKind::Mouse, "mouse", 140)?;
    // The boundary allocates nothing, nor does the detach written during it.
    let mut leaving = Some(mouse);
    let mut written = None;
    let allocations = allocation_counter::measure(|| {
        rings.drain(t3dd_base::Nanos(160), &mut |_| {
            if let Some(mouse) = leaving.take() {
                written = Some(window.detach(
                    mouse,
                    InputKind::Button,
                    EventTime::received(t3dd_base::Nanos(150)),
                ));
            }
        });
    })
    .count_total;
    assert_eq!(allocations, 0);
    assert_eq!(written, Some(Written::Pushed));
    assert_eq!(
        heard.said(commands),
        [
            (0, window_device_words(mouse, 160, true)),
            (1, window_device_words(mouse, 150, false)),
        ]
    );
    // A mouse whose attach does not fit the full ring: said at the resynchronisation of its
    // producer, lost, at the instant of the boundary, and once; its detach after.
    overflow(window, keyboard, 170, 0)?;
    let mouse = attach_to_window(window, DeviceKind::Mouse, "mouse", 180)?;
    assert_eq!(boundary(rings, 190), 0);
    assert_eq!(
        heard.said(commands),
        [(0, window_device_words(mouse, 190, true))]
    );
    window.detach(
        mouse,
        InputKind::Button,
        EventTime::received(t3dd_base::Nanos(200)),
    );
    assert_eq!(boundary(rings, 210), 0);
    assert_eq!(
        heard.said(commands),
        [(1, window_device_words(mouse, 200, false))]
    );
    Ok(())
}

static LENT_TO_OVERFLOWS: LentWindow = Mutex::new(None);
static OVERFLOWS_LENDER: WindowLender = WindowLender {
    lent: &LENT_TO_OVERFLOWS,
};
static P_OVERFLOWS_LENDER: PresentModule = present("window", &["input"], &OVERFLOWS_LENDER);
static OVERFLOWS_RINGS: RingsOut = Mutex::new(None);
static OVERFLOWS_INPUT: InputGivingRings = InputGivingRings {
    out: &OVERFLOWS_RINGS,
};
static P_OVERFLOWS_INPUT: PresentModule = present("input", &[], &OVERFLOWS_INPUT);

/// Fixed (structure): the interval of the reports the test starts with, the top bound of
/// `input.report_interval_ms`: no test lasts it.
const LONG_INTERVAL_MS: u32 = 60_000;

/// Fixed (structure): the interval the test lowers it to, the low bound of the setting.
const SHORT_INTERVAL_MS: u32 = 100;

#[test]
fn ring_overflow_reported_once_per_interval() -> Outcome {
    let WithWindow {
        scheduler,
        mut host,
        commands,
        mut service,
        mut world,
        mut lease,
    } = running_with_window_of(
        &P_OVERFLOWS_INPUT,
        &P_OVERFLOWS_LENDER,
        &LENT_TO_OVERFLOWS,
        &small_rings(LONG_INTERVAL_MS),
    )?;
    let mut rings = rings_left(&OVERFLOWS_RINGS)?;
    let mut heard = Listener::of(&commands, &["input.ring_overflowed"])?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let window = lease
        .value_mut()
        .downcast_mut::<ProducerRing>()
        .ok_or("the ring of the window")?;
    let keyboard = attach_to_window(window, DeviceKind::Keyboard, "keyboard", 1)?;
    // An overflow the boundary has not seen yet asks nothing: nothing is said.
    let first = overflow(window, keyboard, 10, 2)?;
    host.serve(&mut ctx, unbounded());
    assert!(heard.said(&commands).is_empty());
    // Seen, it asks the service of the module, which says it once, with its count; neither
    // allocates.
    assert_eq!(boundary(&mut rings, u64::MAX), 0);
    let served = allocation_counter::measure(|| {
        host.serve(&mut ctx, unbounded());
    });
    assert_eq!(served.count_total, 0);
    let said = heard.said(&commands);
    let [(0, [0, since, total, told, 0, 0])] = said.as_slice() else {
        return Err(format!("one overflow of the window said: {said:?}").into());
    };
    assert_eq!((*since, *total), (first, first));
    // More within the interval: counted, said by nobody.
    let second = overflow(window, keyboard, 20, 0)?;
    assert_eq!(boundary(&mut rings, u64::MAX), 0);
    host.serve(&mut ctx, unbounded());
    assert!(heard.said(&commands).is_empty());
    assert_eq!(
        producer_line(&*ctx.world.resource::<InputState>()?, "window")?.overflowed,
        first + second
    );
    // The interval lowered in operation, then past: the next overflow is said with the one that
    // waited.
    let lowered = (
        "input.report_interval_ms",
        SettingValue::Unsigned(u64::from(SHORT_INTERVAL_MS)),
    );
    assert_eq!(
        change(&mut host, &mut ctx, &mut service, &commands, lowered)?,
        1
    );
    std::thread::sleep(std::time::Duration::from_millis(u64::from(
        SHORT_INTERVAL_MS,
    )));
    let third = overflow(window, keyboard, 30, 1)?;
    assert_eq!(boundary(&mut rings, u64::MAX), 0);
    host.serve(&mut ctx, unbounded());
    let said = heard.said(&commands);
    let [(0, [0, since, total, later, 0, 0])] = said.as_slice() else {
        return Err(format!("one more overflow of the window said: {said:?}").into());
    };
    assert_eq!((*since, *total), (second + third, first + second + third));
    assert!(*later - *told >= u64::from(SHORT_INTERVAL_MS) * t3dd_base::NS_PER_MS);
    drop(lease);
    drop(rings);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

static LENT_TO_DEFERRED: LentWindow = Mutex::new(None);
static DEFERRED_LENDER: WindowLender = WindowLender {
    lent: &LENT_TO_DEFERRED,
};
static P_DEFERRED_LENDER: PresentModule = present("window", &["input"], &DEFERRED_LENDER);
static DEFERRED_RINGS: RingsOut = Mutex::new(None);
static DEFERRED_INPUT: InputGivingRings = InputGivingRings {
    out: &DEFERRED_RINGS,
};
static P_DEFERRED_INPUT: PresentModule = present("input", &[], &DEFERRED_INPUT);

/// Waits until the clock of the module, which its state in `world` holds, reaches `due`,
/// sleeping at each look what is left of it, within `LOOKS` looks: whether it did.
fn clock_reaches(world: &World, due: t3dd_base::Nanos) -> Outcome<bool> {
    let clock = world.resource::<InputState>()?.clock;
    let mut looks = 0;
    while clock.now() < due && looks < LOOKS {
        std::thread::sleep(std::time::Duration::from_nanos(
            due.saturating_since(clock.now()).0,
        ));
        looks += 1;
    }
    Ok(clock.now() >= due)
}

/// Fixed (structure): the tries of the test at a second overflow served within the interval of
/// the one said before it. A try misses only when the machine stalls past the interval between
/// two calls of the test: only a machine that never lets the test run reaches the last.
const WITHIN_TRIES: u64 = 16;

#[test]
fn a_deferred_overflow_is_told_at_its_due() -> Outcome {
    let WithWindow {
        scheduler,
        mut host,
        commands,
        mut service,
        mut world,
        mut lease,
    } = running_with_window_of(
        &P_DEFERRED_INPUT,
        &P_DEFERRED_LENDER,
        &LENT_TO_DEFERRED,
        &small_rings(SHORT_INTERVAL_MS),
    )?;
    let mut rings = rings_left(&DEFERRED_RINGS)?;
    let mut heard = Listener::of(&commands, &["input.ring_overflowed"])?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    // The interval the module runs with, lowered in operation before any overflow: the low
    // bound of the setting, so that the wait for the due is short.
    let lowered = (
        "input.report_interval_ms",
        SettingValue::Unsigned(u64::from(SHORT_INTERVAL_MS)),
    );
    assert_eq!(
        change(&mut host, &mut ctx, &mut service, &commands, lowered)?,
        1
    );
    let window = lease
        .value_mut()
        .downcast_mut::<ProducerRing>()
        .ok_or("the ring of the window")?;
    let keyboard = attach_to_window(window, DeviceKind::Keyboard, "keyboard", 1)?;
    // A first overflow, said at once: nothing waits, no due.
    let mut total = overflow(window, keyboard, 10, 0)?;
    assert_eq!(boundary(&mut rings, u64::MAX), 0);
    host.serve(&mut ctx, unbounded());
    let said = heard.said(&commands);
    let [(0, [0, _, _, told, 0, 0])] = said.as_slice() else {
        return Err(format!("one overflow of the window said: {said:?}").into());
    };
    let mut told = *told;
    assert_eq!(host.service_due(), None, "nothing waits");
    // A second within the interval: the service says nothing, and gives the end of the
    // interval as its due. One served past the interval, on a machine that stalled, is said at
    // once, with its count: the test tries again from it.
    let mut second = None;
    for at in 20..20 + WITHIN_TRIES {
        let more = overflow(window, keyboard, at, 1)?;
        assert_eq!(boundary(&mut rings, u64::MAX), 0);
        host.serve(&mut ctx, unbounded());
        let said = heard.said(&commands);
        match said.as_slice() {
            [] => {
                second = Some(more);
                break;
            }
            [(0, [0, since, all, later, 0, 0])] if (*since, *all) == (more, total + more) => {
                total = *all;
                told = *later;
            }
            _ => return Err(format!("an overflow past the interval said: {said:?}").into()),
        }
    }
    let second = second.ok_or("no overflow served within the interval")?;
    let due = t3dd_base::Nanos(told + u64::from(SHORT_INTERVAL_MS) * t3dd_base::NS_PER_MS);
    assert_eq!(host.service_due(), Some(due), "the end of the interval");
    // At its due, the host serves the module without a request: the overflow that waited is
    // said, with its count, and nothing waits any more.
    assert!(clock_reaches(ctx.world, due)?, "the clock reaches the due");
    let served = host.serve(&mut ctx, unbounded());
    assert_eq!(served.served, 1, "{served:?}");
    let said = heard.said(&commands);
    let [(0, [0, since, all, later, 0, 0])] = said.as_slice() else {
        return Err(format!("the overflow that waited said: {said:?}").into());
    };
    assert_eq!((*since, *all), (second, total + second));
    assert!(*later >= due.0);
    assert_eq!(host.service_due(), None);
    drop(lease);
    drop(rings);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// What tells the overflows of a module of the tests, made by its preparation over the rings of
/// the module, left there for the test to serve by hand.
type ReportOut = Mutex<Option<OverflowReport>>;

/// The module `input` of a test that serves what tells the overflows by hand: the same module,
/// whose preparation leaves in `out` a second report over its rings, at the interval of its
/// settings.
struct InputGivingReport {
    out: &'static ReportOut,
}

impl ModuleDefinition for InputGivingReport {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        MODULE.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let prepared = MODULE.prepared(context)?;
        let values = Values::read(context);
        let report = OverflowReport::new(context, &values.base, &prepared.state.shared)?;
        *self.out.lock().unwrap_or_else(PoisonError::into_inner) = Some(report);
        Ok(Box::new(prepared))
    }
}

static LENT_TO_NO_DUE: LentWindow = Mutex::new(None);
static NO_DUE_LENDER: WindowLender = WindowLender {
    lent: &LENT_TO_NO_DUE,
};
static P_NO_DUE_LENDER: PresentModule = present("window", &["input"], &NO_DUE_LENDER);
static NO_DUE_REPORT: ReportOut = Mutex::new(None);
static NO_DUE_INPUT: InputGivingReport = InputGivingReport {
    out: &NO_DUE_REPORT,
};
static P_NO_DUE_INPUT: PresentModule = present("input", &[], &NO_DUE_INPUT);

#[test]
fn no_overflow_waiting_no_due() -> Outcome {
    let WithWindow {
        scheduler,
        mut host,
        mut world,
        mut lease,
        ..
    } = running_with_window_of(
        &P_NO_DUE_INPUT,
        &P_NO_DUE_LENDER,
        &LENT_TO_NO_DUE,
        &small_rings(LONG_INTERVAL_MS),
    )?;
    let mut report = NO_DUE_REPORT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the report of the module left to the test")?;
    // No overflow at all: a service gives no due.
    report.tell();
    assert_eq!(report.due, None, "no overflow, no due");
    // An overflow said at its service: nothing waits, no due either.
    let window = lease
        .value_mut()
        .downcast_mut::<ProducerRing>()
        .ok_or("the ring of the window")?;
    let keyboard = attach_to_window(window, DeviceKind::Keyboard, "keyboard", 1)?;
    let overflowed = overflow(window, keyboard, 10, 0)?;
    report.tell();
    let window_told = report.told.first().map(|told| told.count);
    assert_eq!(
        window_told,
        Some(overflowed),
        "the overflow of the window said"
    );
    assert_eq!(report.due, None, "the overflow said, nothing waits");
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    drop(report);
    drop(lease);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn window_ring_opened_only_when_taken() -> Outcome {
    let scheduler = scheduler()?;
    // A host without the module `window`: the ring of the window is closed, as `input.status`
    // says; a host with `window` present and switched off: open, offered for a later life.
    for (present, window_open) in [
        ([&P_INPUT].as_slice(), false),
        ([&P_INPUT, &P_WINDOW].as_slice(), true),
    ] {
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(present, DIRECTORY, values(), clock)?;
        let commands = commands_of(&host)?;
        let only_input = |name: ModuleName| name.0 == "input";
        prepare(&mut host, &scheduler, &commands, &[], (&only_input, clock))?;
        let mut world = new_world(types_of(&host))?;
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut world,
        };
        install(&mut host, &mut ctx)?;
        assert_eq!(host.board().state_of("input"), Some(ModuleState::On));
        if present.len() > 1 {
            assert_eq!(host.board().state_of("window"), Some(ModuleState::Off));
        }
        let line = producer_line(&*ctx.world.resource::<InputState>()?, "window")?;
        assert_eq!(line.open, window_open, "{} modules present", present.len());
        host.stop_all(&mut ctx, ChangeCause::HostStop);
    }
    scheduler.stop();
    Ok(())
}
