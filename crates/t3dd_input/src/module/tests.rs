//! The tests of the module `input`, run by the host of the modules as a game runs it: declared,
//! prepared in the background on a scheduler, installed in a world, served, stopped.

use std::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName};
use t3dd_base::{MonotonicClock, NanoDuration, SessionSeed, TrackId};
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput,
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
use crate::devices::{DeviceKind, InputPath};
use crate::record::{InputKind, NO_WINDOW};
use crate::ring::{EventTime, ProducerRing, Written};

/// What a test gives back: a failure is said by its message.
pub(super) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The track of the tests.
pub(super) const TRACK: TrackId = TrackId::from_raw(0);

/// The directory of the tests: no module beyond those present.
static DIRECTORY: &[KnownModule] = &[];

/// The values of the host of the tests.
fn values() -> ModuleHostValues {
    ModuleHostValues {
        history_records: NonZeroUsize::MIN.saturating_add(255),
        install_budget_fraction: 0.25,
        prepare_warn: NanoDuration(100_000_000),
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
    )?;
    host.attach_commands(Arc::clone(commands));
    Ok(())
}

/// What a service point of the tests is lent: no settings service, no deadline.
pub(super) fn unbounded() -> ServeLent<'static> {
    ServeLent {
        settings: None,
        deadline: None,
    }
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

#[test]
fn the_ring_of_the_window_reaches_the_module_that_requires_input() -> Outcome {
    let scheduler = scheduler()?;
    let commands = empty_commands()?;
    let threads = scheduler.thread_list().len();
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_INPUT, &P_WINDOW], DIRECTORY, values(), clock)?;
    prepare(&mut host, &scheduler, &commands, &[], true)?;
    let mut world = new_world(TypeRegistry::new())?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    // The witness wrote on the ring of the window: it was offered open, of the producer
    // `Window`.
    assert_eq!(host.state_of("input"), Some(ModuleState::On));
    assert_eq!(host.state_of("window"), Some(ModuleState::On));
    host.serve(&mut ctx, unbounded());
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert_eq!(host.state_of("input"), Some(ModuleState::Off));
    // Nothing stays: no thread of the module.
    assert_eq!(scheduler.thread_list().len(), threads);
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
    // Pure: a second call declares the same.
    assert!(declared.same_as(&MODULE.declare()?));
    Ok(())
}
