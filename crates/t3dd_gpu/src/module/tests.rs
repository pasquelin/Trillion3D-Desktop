//! The tests of the module `gpu`, run by the host of the modules as a game runs it: declared,
//! prepared in the background on a scheduler, installed in a world, served, stopped. The
//! realizations are the reference backend over adapters each test gives.

use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock};
use t3dd_base::{NanoDuration, SessionSeed, TrackId};
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput,
};
use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry, World};
use t3dd_module::{
    InitialState, LoadFingerprint, ModuleHost, ModuleHostValues, ModuleState, PrepareInputs,
    PresentModule, ServeLent, ServiceContext,
};
use t3dd_settings::fact_names::{HOST_PROFILE, OS_VERSION};
use t3dd_settings::{FactSet, FactValue, SettingSetValue};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::*;
use crate::backend::{DeviceBackend, GpuBackend};
use crate::commands::status::{ChoiceFallback, GPU_RESOURCES, GpuStatus};
use crate::model::capability::GpuCapabilities;
use crate::model::identity::{AdapterKind, ApiFamily, FloorVerdict, GpuAdapterInfo};
use crate::reference::{ALL_LINKS, ReferenceBackend, simulated_adapter, simulated_profile};
use crate::settings::base::HeadlessChoice;

/// What a test gives back: a failure is said by its message.
type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the bound of a wait for something that must come. Only a hang reaches
/// it: a slow machine does not change the result.
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// The track of the tests.
const TRACK: TrackId = TrackId::from_raw(0);

/// What an adapter under the floor misses in these tests, and why.
const BELOW: FloorVerdict = FloorVerdict::Below {
    missing: "gpu.family.apple7",
    reason: "Mac with an Intel processor (family Mac2)",
};

/// An adapter `id` of `kind` and `floor`, of the column of Vulkan, carrying every link.
fn adapter(id: u64, kind: AdapterKind, floor: FloorVerdict) -> GpuAdapterInfo {
    simulated_adapter(
        AdapterId(id),
        kind,
        floor,
        simulated_profile(ApiFamily::Vulkan, ALL_LINKS),
    )
    .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"))
}

/// The reference backend over `adapters`, boxed.
fn backend_of(adapters: Vec<GpuAdapterInfo>) -> Result<Box<dyn GpuBackend>, GpuError> {
    Ok(Box::new(ReferenceBackend::new(adapters)))
}

/// A card at the floor and one under it: the module opens the first.
fn card_and_old_card(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    backend_of(vec![
        adapter(0x1f, AdapterKind::Discrete, FloorVerdict::Meets),
        adapter(0x2a, AdapterKind::Discrete, BELOW),
    ])
}

/// The realizations the tests make, named as `auto` takes them.
const fn realization(
    make: fn(&BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError>,
) -> Realization {
    Realization {
        backend: BackendChoice::Vulkan,
        make,
    }
}

/// The values of the host of the tests.
fn values() -> ModuleHostValues {
    ModuleHostValues {
        history_records: NonZeroUsize::MIN.saturating_add(255),
        install_budget_fraction: 0.25,
        prepare_warn: NanoDuration(100_000_000),
    }
}

/// The directory of the tests: no module beyond those present.
static DIRECTORY: &[KnownModule] = &[];

/// The entry of the generated list for `module`, under the name `gpu`.
const fn present(module: &'static GpuModule) -> PresentModule {
    PresentModule {
        name: ModuleName("gpu"),
        extra_domains: &[],
        requires: &[],
        hosts: HostSet::of(&[HostKind::Game]),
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

/// A scheduler of two workers of frame and one of service, on a machine given rather than
/// read.
fn scheduler() -> Outcome<Scheduler> {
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

/// A world whose types hold the state of the module.
fn new_world() -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare_resources(&GPU_RESOURCES);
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

/// The host the registries of the commands of the tests serve: it has a GPU.
fn host_facts() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::GPU,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: 120,
        project_fingerprint: 0x5e7,
    }
}

/// The frozen registry of the commands of the tests.
fn commands() -> Outcome<Arc<Registry>> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let builder = RegistryBuilder::new(DIRECTORY, &settings, host_facts());
    Ok(Arc::new(builder.freeze()?))
}

/// What a host of the tests starts with: the facts and the copies of the settings each
/// preparation reads, and whether the module starts on.
struct Start {
    facts: FactSet,
    settings: Vec<Box<dyn SettingSetValue>>,
    on: bool,
}

impl Start {
    /// The module on, with these settings, no fact.
    fn on(settings: Vec<Box<dyn SettingSetValue>>) -> Self {
        Self {
            facts: FactSet::new(),
            settings,
            on: true,
        }
    }
}

/// The host of the module `present`, declared and prepared on `scheduler`.
fn host_of(
    present: &'static PresentModule,
    start: &Start,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
) -> Result<ModuleHost, EngineError> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[present], DIRECTORY, values(), clock)?;
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| start.on,
        &mut |_| {
            start.settings.iter().fold(
                PrepareInputs::new(Arc::clone(commands), start.facts.clone(), clock),
                |inputs, copy| inputs.with_settings(copy.clone_set()),
            )
        },
    )?;
    host.attach_commands(Arc::clone(commands));
    Ok(host)
}

/// What a service point of the tests is lent: no settings service, no deadline.
fn unbounded() -> ServeLent<'static> {
    ServeLent {
        settings: None,
        deadline: None,
    }
}

/// Serves `host` until `done`, at most `WAIT_LIMIT`: whether it came.
fn serve_until(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut done: impl FnMut(&ModuleHost) -> bool,
) -> bool {
    let start = Instant::now();
    while !done(host) {
        if start.elapsed() > WAIT_LIMIT {
            return false;
        }
        host.serve(ctx, unbounded());
        std::thread::yield_now();
    }
    true
}

/// The status the commands read in `world`.
fn status(world: &World) -> Outcome<GpuStatus> {
    Ok(world.resource::<GpuState>()?.status.clone())
}

/// The settings of the choice of adapter, `choice` and the processor's adapters allowed.
fn choosing(choice: &str) -> Box<dyn SettingSetValue> {
    Box::new(GpuAdapterSettings {
        choice: choice.to_owned(),
        allow_software: true,
    })
}

static OPENS: GpuModule = GpuModule::new(&[realization(card_and_old_card)], None);
static P_OPENS: PresentModule = present(&OPENS);

#[test]
fn a_choice_that_names_nothing_falls_back_to_auto_and_says_it() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    for (choice, code) in [
        // A rank past the list.
        ("rank:7", codes::ADAPTER_NOT_FOUND),
        // An identifier the list does not hold.
        ("id:5", codes::ADAPTER_NOT_FOUND),
        // An adapter under the floor: never opened.
        ("id:2a", codes::ADAPTER_BELOW_FLOOR),
    ] {
        let start = Start::on(vec![choosing(choice)]);
        let mut host = host_of(&P_OPENS, &start, &scheduler, &commands)?;
        let mut world = new_world()?;
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut world,
        };
        host.install_all(&mut ctx)?;
        assert_eq!(host.state_of("gpu"), Some(ModuleState::On), "{choice}");
        let said = status(ctx.world)?;
        assert_eq!(said.state, "open");
        assert_eq!(said.adapter, "id:1f", "{choice}: the rule of auto opened");
        assert_eq!(
            said.choice_fallback,
            Some(ChoiceFallback {
                asked: choice.to_owned(),
                code: code.as_str().to_owned(),
            }),
            "{choice}"
        );
        host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
        assert!(
            world.resource::<GpuState>().is_err(),
            "{choice}: nothing stays"
        );
    }
    // A choice that names an adapter at the floor opens it, without a fallback.
    let start = Start::on(vec![choosing("rank:0")]);
    let mut host = host_of(&P_OPENS, &start, &scheduler, &commands)?;
    let mut world = new_world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    assert_eq!(status(ctx.world)?.choice_fallback, None);
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn driver_identity_takes_the_os_version_fact() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut seen = Vec::new();
    for version in ["15.2.1", "16.0"] {
        let start = Start {
            facts: FactSet::new().with(OS_VERSION, FactValue::Text(version.into())),
            settings: Vec::new(),
            on: true,
        };
        let mut host = host_of(&P_OPENS, &start, &scheduler, &commands)?;
        let mut world = new_world()?;
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut world,
        };
        host.install_all(&mut ctx)?;
        let packed = OsVersion::parse(version).map(OsVersion::packed);
        let listed: Vec<u64> = ctx
            .world
            .resource::<GpuState>()?
            .adapters
            .adapters
            .iter()
            .map(|adapter| adapter.os_version)
            .collect();
        // Every adapter listed carries it, under the floor or not.
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|&os| Some(os) == packed), "{version}");
        seen.push(listed[0]);
        host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    }
    // Another version, another identity.
    assert_ne!(seen[0], seen[1]);
    // Absent, the identity holds no version, and the status says so.
    let mut host = host_of(&P_OPENS, &Start::on(Vec::new()), &scheduler, &commands)?;
    let mut world = new_world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    assert_eq!(status(ctx.world)?.os_version, "absent");
    assert!(
        ctx.world
            .resource::<GpuState>()?
            .adapters
            .adapters
            .iter()
            .all(|adapter| adapter.os_version == 0)
    );
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The times the adapters of `ARRIVING` were made, and listed.
static ARRIVING_MADE: AtomicUsize = AtomicUsize::new(0);
static ARRIVING_LISTED: AtomicUsize = AtomicUsize::new(0);

/// A backend whose first listing finds only an adapter under the floor, and every later one a
/// card at the floor: an adapter that came.
struct Arriving {
    inner: ReferenceBackend,
}

impl GpuBackend for Arriving {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError> {
        if ARRIVING_LISTED.fetch_add(1, Ordering::Relaxed) == 0 {
            return Ok(vec![adapter(0x2a, AdapterKind::Discrete, BELOW)]);
        }
        self.inner.adapters()
    }

    fn open(
        &mut self,
        adapter: AdapterId,
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
    ) -> Result<Box<dyn DeviceBackend>, GpuError> {
        self.inner.open(adapter, capabilities, options)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Makes `Arriving`, and counts it.
fn arriving(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    ARRIVING_MADE.fetch_add(1, Ordering::Relaxed);
    Ok(Box::new(Arriving {
        inner: ReferenceBackend::new(vec![adapter(
            0x1f,
            AdapterKind::Discrete,
            FloorVerdict::Meets,
        )]),
    }))
}

/// Only an adapter under the floor.
fn old_card_only(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    backend_of(vec![adapter(0x2a, AdapterKind::Discrete, BELOW)])
}

static WAITS: GpuModule = GpuModule::new(&[realization(old_card_only)], None);
static P_WAITS: PresentModule = present(&WAITS);
static COMES: GpuModule = GpuModule {
    asks_service_when_blocked: true,
    ..GpuModule::new(&[realization(arriving)], None)
};
static P_COMES: PresentModule = present(&COMES);

#[test]
fn no_usable_adapter_blocks_the_module_by_name() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    // No adapter it may open: the start goes on, the module waits, blocked, by its name, and
    // places nothing; served, it stays so.
    let mut host = host_of(&P_WAITS, &Start::on(Vec::new()), &scheduler, &commands)?;
    let mut world = new_world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    let blocked = Some(ModuleState::Blocked {
        capability: "gpu.adapter",
    });
    for _ in 0..5 {
        host.serve(&mut ctx, unbounded());
        assert_eq!(host.state_of("gpu"), blocked);
    }
    assert!(ctx.world.resource::<GpuState>().is_err());
    let mut given = Vec::new();
    host.capabilities(&mut given);
    assert!(given.is_empty());
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);

    // An adapter comes: asked its service, the module reads the adapters of the system it kept
    // again, never makes another, and runs, without being switched on again.
    let mut host = host_of(&P_COMES, &Start::on(Vec::new()), &scheduler, &commands)?;
    let mut world = new_world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    assert!(serve_until(&mut host, &mut ctx, |host| {
        host.state_of("gpu") == Some(ModuleState::On)
    }));
    assert_eq!(ARRIVING_MADE.load(Ordering::Relaxed), 1);
    assert_eq!(ARRIVING_LISTED.load(Ordering::Relaxed), 2);
    assert_eq!(status(ctx.world)?.adapter, "id:1f");
    let mut given = Vec::new();
    host.capabilities(&mut given);
    assert_eq!(given, ["gpu"]);
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

static EMPTY: GpuModule = GpuModule::new(&[], None);
static P_EMPTY: PresentModule = present(&EMPTY);
static REFERENCE_ONLY: GpuModule = GpuModule::new(
    &[],
    Some(Realization {
        backend: BackendChoice::Reference,
        make: card_and_old_card,
    }),
);
static P_REFERENCE_ONLY: PresentModule = present(&REFERENCE_ONLY);

#[test]
fn a_backend_absent_from_the_binary_fails_by_name() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let asking = |backend| -> Box<dyn SettingSetValue> {
        Box::new(GpuSettings {
            backend,
            ..GpuSettings::default()
        })
    };
    // A binary without any realization: `auto` finds none, and says it.
    let Err(error) = host_of(&P_EMPTY, &Start::on(Vec::new()), &scheduler, &commands) else {
        panic!("auto without a realization fails");
    };
    assert!(error.to_string().contains("gpu.backend_absent"), "{error}");
    // `auto` tries the realizations of the platform only, never the reference backend.
    let Err(error) = host_of(
        &P_REFERENCE_ONLY,
        &Start::on(Vec::new()),
        &scheduler,
        &commands,
    ) else {
        panic!("auto never takes the reference backend");
    };
    assert!(error.to_string().contains("gpu.backend_absent"), "{error}");
    // A realization the binary does not hold: refused by its name, never another taken.
    let start = Start::on(vec![asking(BackendChoice::Metal)]);
    let Err(error) = host_of(&P_REFERENCE_ONLY, &start, &scheduler, &commands) else {
        panic!("metal is absent");
    };
    assert!(error.to_string().contains("gpu.backend_absent"), "{error}");
    let refused = REFERENCE_ONLY
        .tried(BackendChoice::Metal)
        .err()
        .map(|error| error.message.to_string());
    assert_eq!(
        refused.as_deref(),
        Some(
            "the realization metal is not in this binary; choose auto, or a binary of its platform; this binary holds: reference"
        )
    );
    // The one it holds opens.
    let start = Start::on(vec![asking(BackendChoice::Reference)]);
    let mut host = host_of(&P_REFERENCE_ONLY, &start, &scheduler, &commands)?;
    let mut world = new_world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    assert_eq!(status(ctx.world)?.realization, "reference");
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The times `counted` made its backend.
static COUNTED_MADE: AtomicUsize = AtomicUsize::new(0);

/// A card at the floor, its making counted.
fn counted(options: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    COUNTED_MADE.fetch_add(1, Ordering::Relaxed);
    card_and_old_card(options)
}

static HEADLESS: GpuModule = GpuModule::new(&[realization(counted)], None);
static P_HEADLESS: PresentModule = present(&HEADLESS);

#[test]
fn a_host_without_a_window_under_none_withholds_the_gpu() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let start = Start {
        facts: FactSet::new().with(
            HOST_PROFILE,
            FactValue::Text(HostProfile::Headless.as_str().into()),
        ),
        settings: vec![Box::new(GpuSettings {
            headless: HeadlessChoice::None,
            ..GpuSettings::default()
        })],
        on: true,
    };
    let mut host = host_of(&P_HEADLESS, &start, &scheduler, &commands)?;
    let mut world = new_world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    // Installed, not blocked; no backend made, no device; the capability withheld.
    assert_eq!(host.state_of("gpu"), Some(ModuleState::On));
    assert_eq!(COUNTED_MADE.load(Ordering::Relaxed), 0);
    assert_eq!(status(ctx.world)?.state, "off");
    let mut given = Vec::new();
    host.capabilities(&mut given);
    assert!(given.is_empty());
    // No fact of a device that is not.
    let mut published = FactSet::new();
    host.board().take_facts(&mut published);
    assert_eq!(published.members(facts::GPU_FACTS).count(), 0);
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// Two cards and an adapter on the processor; one card under the floor.
fn two_cards_and_the_processor(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    backend_of(vec![
        adapter(0x1f, AdapterKind::Discrete, FloorVerdict::Meets),
        adapter(0x2a, AdapterKind::Discrete, BELOW),
        adapter(0x3c, AdapterKind::Software, FloorVerdict::Meets),
    ])
}

static PUBLISHES: GpuModule = GpuModule::new(&[realization(two_cards_and_the_processor)], None);
static P_PUBLISHES: PresentModule = present(&PUBLISHES);

#[test]
fn the_facts_of_the_device_are_published_once_it_is_open() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    for (allow_software, count) in [(true, 2), (false, 1)] {
        let start = Start::on(vec![Box::new(GpuAdapterSettings {
            choice: String::from("auto"),
            allow_software,
        })]);
        let host = host_of(&P_PUBLISHES, &start, &scheduler, &commands)?;
        let mut published = FactSet::new();
        host.board().take_facts(&mut published);
        let names: Vec<&str> = published
            .members(facts::GPU_FACTS)
            .map(|(name, _)| name)
            .collect();
        // Every fact of the table, named once.
        assert_eq!(names.len(), 12, "{names:?}");
        let fact = |name| published.get(name).clone();
        // The adapters `auto` may take: at the floor, on the processor only where allowed.
        assert_eq!(
            fact("gpu.adapter_count"),
            FactValue::Unsigned(count),
            "{allow_software}"
        );
        // The generation spoken under the reference backend, and its family.
        assert_eq!(fact("gpu.api"), FactValue::Text("reference".into()));
        assert_eq!(fact("gpu.family"), FactValue::Text("reference".into()));
        assert_eq!(fact("gpu.unified_memory"), FactValue::Bool(true));
        assert_eq!(fact("gpu.tile_based"), FactValue::Bool(false));
        // Under Direct3D 12 only: published absent.
        assert_eq!(fact("gpu.render_pass_tier"), FactValue::Absent);
        // The asynchronous compute is never presumed; mesh and rays take their native paths.
        assert_eq!(fact("gpu.queue.async_native"), FactValue::Bool(false));
        assert_eq!(fact("gpu.mesh"), FactValue::Bool(true));
        assert_eq!(fact("gpu.rays"), FactValue::Bool(true));
        assert_eq!(fact("gpu.indirect_level"), FactValue::Unsigned(2));
        assert_eq!(
            fact("gpu.memory.budget_bytes"),
            FactValue::Unsigned(u64::MAX)
        );
        assert_eq!(
            fact("gpu.memory.device_bytes"),
            FactValue::Unsigned(u64::MAX)
        );
    }
    scheduler.stop();
    Ok(())
}
