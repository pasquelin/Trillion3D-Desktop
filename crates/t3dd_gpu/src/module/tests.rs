//! The tests of the module `gpu`, run by the host of the modules as a game runs it: declared,
//! prepared in the background on a scheduler, installed in a world, served, stopped. The
//! realizations are the reference backend over adapters each test gives.

use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use t3dd_topology::{CpuTopology, ReadBack, ThreadClass};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, allocations_of};
use t3dd_base::{HostKind, HostProfile, HostSet, MonotonicClock, NO_MODULES, TickIndex};
use t3dd_command::grammar::cited_below::JOURNAL_READ;
use t3dd_command::test_support::{CommandGate, Heard};
use t3dd_command::{CallRequest, Capabilities, Envelope, HostFacts, Plan, Registry, Status};
use t3dd_ecs::World;
use t3dd_ecs::test_support::{empty_world, test_world};
use t3dd_module::test_support::{
    self, PrepareGiven, TEST_DEDICATED_THREADS, host_values, types_of,
};
use t3dd_module::{
    ChangeCause, ModuleHost, ModuleState, PresentModule, ServeLent, ServeReport, ServiceContext,
};
use t3dd_settings::fact_names::{
    GPU_ADAPTER_COUNT, GPU_API, GPU_FAMILY, GPU_INDIRECT_LEVEL, GPU_MEMORY_BUDGET_BYTES,
    GPU_MEMORY_DEVICE_BYTES, GPU_MESH, GPU_QUEUE_ASYNC_NATIVE, GPU_RAYS, GPU_RENDER_PASS_TIER,
    GPU_TILE_BASED, GPU_UNIFIED_MEMORY, HOST_PROFILE, OS_VERSION,
};
use t3dd_settings::{FactSet, FactValue, KNOWN_FACTS, SettingSetValue, name_matches};
use t3dd_tasks::Scheduler;
use t3dd_tasks::test_support::test_scheduler;

use super::*;
use crate::backend::{DeviceBackend, GpuBackend};
use crate::commands::RereadResult;
use crate::commands::status::{
    AdapterEntry, AdapterList, CapabilityEntry, CapabilityList, ChoiceFallback, GpuStatus,
};
use crate::memory::budget::MemoryPressure;
use crate::model::capability::GpuCapabilities;
use crate::model::identity::{
    AdapterKind, ApiFamily, FloorVerdict, GpuAdapterInfo, GpuApiLevel, intern_adapter_name,
};
use crate::reference::{
    ALL_LINKS, REFERENCE_ADAPTER, REFERENCE_REALIZATION, ReferenceBackend, ReferenceDevice,
    SIMULATED_BUDGET_BYTES, simulated_profile,
};
use crate::settings::base::{HeadlessChoice, INDIRECT_MAX_LEVEL_RULE_CAP, MetalApi};
use crate::test_support::BELOW;

/// The facts `gpu.*` the table of the known facts names, each once, given by the module.
fn gpu_fact_count() -> usize {
    KNOWN_FACTS
        .iter()
        .filter(|fact| fact.provider == MODULE_NAME.0 && name_matches(facts::GPU_FACTS, fact.name))
        .count()
}

/// An adapter `id` of `kind` and `floor`, of the column of Vulkan, carrying every link.
fn adapter(id: u64, kind: AdapterKind, floor: FloorVerdict) -> GpuAdapterInfo {
    crate::test_support::adapter(id, kind, floor, ApiFamily::Vulkan)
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

/// The device `module` opens for `values`, on the calling thread: the opening a preparation
/// does on the thread that opens a device, without the thread.
fn open_here(
    module: &GpuModule,
    values: &Values,
    os_version: Option<OsVersion>,
    kept: Kept,
) -> Result<Opened, Unopened> {
    module
        .order(values, os_version)
        .and_then(|order| GpuModule::open(order, kept))
}

/// The realizations the tests make, named as `auto` takes them.
pub(crate) const fn realization(
    make: fn(&BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError>,
) -> Realization {
    Realization {
        backend: BackendChoice::Vulkan,
        make,
    }
}

/// The scheduler of the tests, on a machine of `TEST_CORES` cores given rather than read.
pub(crate) fn scheduler() -> Outcome<Scheduler> {
    Ok(test_scheduler(&CpuTopology::given_one_level(
        t3dd_topology::test_support::TEST_CORES,
    )?)?)
}

/// The entry of the generated list for `module`, under the name `gpu`.
pub(crate) const fn present(module: &'static GpuModule) -> PresentModule {
    PresentModule::new(
        crate::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        module,
    )
}

/// A world whose types hold the resources the modules of `host` declare, as the facade
/// declares them before it freezes the types.
pub(crate) fn new_world(host: &ModuleHost) -> Outcome<World> {
    Ok(test_world(types_of(host))?)
}

/// The module of `host` installed in `world` by the first service point: the context of its
/// service points. An installation that failed is the error.
fn installed<'w>(host: &mut ModuleHost, world: &'w mut World) -> Outcome<ServiceContext<'w>> {
    let mut ctx = ServiceContext::main(world);
    if serve_point(host, &mut ctx).failed > 0 {
        return Err("the installation of the module failed".into());
    }
    Ok(ctx)
}

/// The capabilities `host` gives.
fn given(host: &ModuleHost) -> Vec<&'static str> {
    let mut given = Vec::new();
    host.capabilities(&mut given);
    given
}

/// The facts the board of `host` holds, taken.
fn facts_of(host: &ModuleHost) -> FactSet {
    let mut published = FactSet::new();
    host.board().take_facts(&mut published);
    published
}

use crate::commands::memory::{
    GpuMemoryStatusCommand, GpuMemoryTrimCommand, GpuQueueListCommand, GpuResourceGetCommand,
    GpuResourceListCommand,
};
use crate::commands::read::{GpuQueueWaitCommand, GpuResourceReadCommand, GpuTextureExportCommand};
use crate::commands::{
    GpuAdapterListCommand, GpuAdapterRereadCommand, GpuCapabilityGetCommand,
    GpuCapabilityListCommand, GpuStatusCommand,
};
use t3dd_command::test_support::test_registry_builder;
use t3dd_module::commands::ModuleEnableCommand;

/// Fixed (structure): the steps a second of the main track of the tests plays.
const STEPS_PER_SECOND: u32 = 120;

/// The frozen registry of the commands of the tests: the set of the device the module
/// declares, whose topics its preparation takes.
pub(crate) fn commands() -> Outcome<Arc<Registry>> {
    let mut builder = test_registry_builder(
        NO_MODULES,
        HostFacts {
            capabilities: Capabilities::GPU,
            ..HostFacts::for_tests()
        },
    );
    builder.add_set(&commands::memory::SET)?;
    builder.add_set(&commands::pipeline::SET)?;
    builder.add_set(&commands::validate::SET)?;
    Ok(Arc::new(builder.freeze()?))
}

/// What a host of the tests starts with: the facts and the copies of the settings each
/// preparation reads, and whether the module starts on.
pub(crate) struct Start {
    facts: FactSet,
    settings: Vec<Box<dyn SettingSetValue>>,
    on: bool,
}

impl Start {
    /// A host without a window, under `gpu.headless = none`, the module on.
    fn headless_none() -> Self {
        Self {
            facts: FactSet::new().with(
                HOST_PROFILE,
                FactValue::Text(HostProfile::Headless.as_str().into()),
            ),
            settings: vec![Box::new(GpuSettings {
                headless: HeadlessChoice::None,
                ..GpuSettings::default()
            })],
            on: true,
        }
    }

    /// The module on, with these settings, no fact.
    pub(crate) fn on(settings: Vec<Box<dyn SettingSetValue>>) -> Self {
        Self {
            facts: FactSet::new(),
            settings,
            on: true,
        }
    }
}

/// The host of the module `present`, declared and prepared on `scheduler`.
pub(crate) fn host_of(
    present: &'static PresentModule,
    start: &Start,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
) -> Result<ModuleHost, EngineError> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[present],
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    )?;
    prepare(&mut host, start, scheduler, commands, clock)?;
    Ok(host)
}

/// Prepares `host` on `scheduler`, its preparations reading `commands` and what `start` gives.
fn prepare(
    host: &mut ModuleHost,
    start: &Start,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    clock: MonotonicClock,
) -> Result<(), EngineError> {
    let given = PrepareGiven {
        facts: &start.facts,
        settings: &start.settings,
        clock,
    };
    test_support::prepare(host, scheduler, commands, &given, &|_| start.on)
}

/// The device of the module, as the state in `world` reaches it.
pub(crate) fn device_of(world: &World) -> Outcome<Arc<GpuDevice>> {
    Ok(world
        .resource::<GpuState>()?
        .device()
        .map_err(|_| "the state reaches the device of the module")?)
}

/// A service point of the tests, as the facade makes it once the graphs of steps of the
/// generation the modules want are installed: no settings service, no budget.
pub(crate) fn serve_point(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> ServeReport {
    serve_point_lending(host, ctx, None)
}

/// A service point of the tests that lends `settings`, the settings service whose pass it
/// gives to the modules; no budget.
fn serve_point_lending(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: Option<&mut t3dd_settings::commands::SettingsService>,
) -> ServeReport {
    let wanted = host.board().wanted_generation();
    host.graphs_in_force(wanted);
    host.serve(
        ctx,
        ServeLent {
            settings,
            budget: None,
        },
    )
}

/// Serves `host` until `done`, at most `TEST_WAIT_LIMIT`: whether it came.
fn serve_until(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut done: impl FnMut(&ModuleHost) -> bool,
) -> bool {
    // No pause but a yield of the thread between two looks: each look serves a point.
    t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        if done(host) {
            return true;
        }
        serve_point(host, ctx);
        false
    })
}

/// The status the commands read in `world`.
fn status(world: &World) -> Outcome<GpuStatus> {
    Ok(world.resource::<GpuState>()?.status.clone())
}

/// The adapters the commands list in `world`.
fn adapters_listed(world: &World) -> Outcome<Vec<AdapterEntry>> {
    Ok(world.resource::<GpuState>()?.adapters.adapters.clone())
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
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        assert_eq!(
            host.board().state_of(crate::MODULE_NAME.0),
            Some(ModuleState::On),
            "{choice}"
        );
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
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert!(
            world.resource::<GpuState>().is_err(),
            "{choice}: nothing stays"
        );
        // Stopped, every fact `gpu.*` it published goes absent.
        let published = facts_of(&host);
        let left: Vec<(&str, &FactValue)> = published.members(facts::GPU_FACTS).collect();
        assert_eq!(left.len(), gpu_fact_count(), "{choice}");
        assert!(
            left.iter().all(|(_, value)| **value == FactValue::Absent),
            "{choice}: {left:?}"
        );
    }
    // A choice that names an adapter at the floor opens it, without a fallback.
    let start = Start::on(vec![choosing("rank:0")]);
    let mut host = host_of(&P_OPENS, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    assert_eq!(status(ctx.world)?.choice_fallback, None);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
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
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let packed = OsVersion::parse(version).map(OsVersion::packed);
        let listed: Vec<u64> = adapters_listed(ctx.world)?
            .iter()
            .map(|adapter| adapter.os_version)
            .collect();
        // Every adapter listed carries it, under the floor or not.
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|&os| Some(os) == packed), "{version}");
        seen.push(listed[0]);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
    }
    // Another version, another identity.
    assert_ne!(seen[0], seen[1]);
    // Absent, the identity holds no version, and the status says so.
    let mut host = host_of(&P_OPENS, &Start::on(Vec::new()), &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    assert_eq!(status(ctx.world)?.os_version, "absent");
    assert!(
        adapters_listed(ctx.world)?
            .iter()
            .all(|adapter| adapter.os_version == 0)
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// A backend whose list of adapters changes from one listing to the next: `list` gives that of
/// the listing at its rank, counted by `listed`, from the adapters of `inner`.
struct Changing {
    inner: ReferenceBackend,
    listed: &'static AtomicUsize,
    list: fn(usize, &mut ReferenceBackend) -> Result<Vec<GpuAdapterInfo>, GpuError>,
}

impl GpuBackend for Changing {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError> {
        let rank = self.listed.fetch_add(1, Ordering::Relaxed);
        (self.list)(rank, &mut self.inner)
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

/// The times the backend of `arriving` was made, and listed its adapters.
static ARRIVING_MADE: AtomicUsize = AtomicUsize::new(0);
static ARRIVING_LISTED: AtomicUsize = AtomicUsize::new(0);

/// A backend whose first listing finds only an adapter under the floor, and every later one a
/// card at the floor: an adapter that came. Its making is counted.
fn arriving(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    ARRIVING_MADE.fetch_add(1, Ordering::Relaxed);
    Ok(Box::new(Changing {
        inner: ReferenceBackend::new(vec![adapter(
            0x1f,
            AdapterKind::Discrete,
            FloorVerdict::Meets,
        )]),
        listed: &ARRIVING_LISTED,
        list: |rank, inner| {
            if rank == 0 {
                return Ok(vec![adapter(0x2a, AdapterKind::Discrete, BELOW)]);
            }
            inner.adapters()
        },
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
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    let blocked = Some(ModuleState::Blocked {
        capability: "gpu.adapter",
    });
    for _ in 0..5 {
        serve_point(&mut host, &mut ctx);
        assert_eq!(host.board().state_of(crate::MODULE_NAME.0), blocked);
    }
    assert!(ctx.world.resource::<GpuState>().is_err());
    assert!(given(&host).is_empty());
    host.stop_all(&mut ctx, ChangeCause::HostStop);

    // An adapter comes: asked its service, the module reads the adapters of the system it kept
    // again, never makes another, and runs, without being switched on again.
    let mut host = host_of(&P_COMES, &Start::on(Vec::new()), &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    assert!(serve_until(&mut host, &mut ctx, |host| {
        host.board().state_of(crate::MODULE_NAME.0) == Some(ModuleState::On)
    }));
    assert_eq!(ARRIVING_MADE.load(Ordering::Relaxed), 1);
    assert_eq!(ARRIVING_LISTED.load(Ordering::Relaxed), 2);
    assert_eq!(status(ctx.world)?.adapter, "id:1f");
    assert_eq!(given(&host), [crate::MODULE_NAME.0]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// Fixed (format): what the realization without a driver could not make.
const NO_DRIVER_OBJECT: &str = "the instance of the test";

/// A realization whose driver is absent: it makes no backend.
fn no_driver(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    Err(GpuError::NativeRefused {
        object: NO_DRIVER_OBJECT,
    })
}

/// Only an adapter on the processor, at the floor.
fn processor_only(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    backend_of(vec![adapter(
        0x3c,
        AdapterKind::Software,
        FloorVerdict::Meets,
    )])
}

/// One realization under the floor, one without a driver, one on the processor. Used by one
/// test only: the journal is shared by every test of the binary running at once, and the lines
/// that test counts are its own because no other module has the realizations `console` and
/// `d3d12`, nor gives its counts, and the one of `metal` without a driver is written only by
/// it and by `NO_DRIVER`, which the same test prepares after it; another test that prepared
/// either would make those counts wrong.
static MIXED: GpuModule = GpuModule::new(
    &[
        Realization {
            backend: BackendChoice::Console,
            make: old_card_only,
        },
        Realization {
            backend: BackendChoice::Metal,
            make: no_driver,
        },
        Realization {
            backend: BackendChoice::D3d12,
            make: processor_only,
        },
    ],
    None,
);
static P_MIXED: PresentModule = present(&MIXED);
static NO_DRIVER: GpuModule = GpuModule::new(
    &[Realization {
        backend: BackendChoice::Metal,
        make: no_driver,
    }],
    None,
);

/// The records of the channel `channel` numbered past `after` that hold `text`, once every
/// record written before this call is in the history. Waits for drains, never for a time.
pub(crate) fn journal_lines_after(after: u64, channel: &str, text: &str) -> Outcome<usize> {
    if !t3dd_journal::test_support::settle_within(TEST_WAIT_LIMIT) {
        return Err("the journal was never drained".into());
    }
    Ok(t3dd_journal::test_support::count_after(after, Some(channel), text).0)
}

/// What the journal says of the realization without a driver as a preparation skips it.
const NO_DRIVER_SAID: &str = "the realization metal lists no adapter";

#[test]
fn a_blocked_module_says_what_every_realization_saw() -> Outcome {
    let values = Values {
        adapter: GpuAdapterSettings {
            choice: String::from("auto"),
            allow_software: false,
        },
        ..Values::default()
    };
    let reason = |module: &GpuModule| match open_here(module, &values, None, Kept::default()) {
        Err(Unopened::Blocked { reason, .. }) => Ok(reason),
        Err(Unopened::Failed(error)) => Err(format!("blocked, not failed: {error}")),
        Ok(_) => Err(String::from("blocked, not opened")),
    };
    // One realization lists a card under the floor, one has no driver, one lists an adapter on
    // the processor that is refused: the reason adds up what each saw, and the refusal of the
    // one without a driver is in the journal of the module.
    let before = t3dd_journal::newest_sequence();
    assert_eq!(
        reason(&MIXED)?,
        GpuError::NoUsableAdapter {
            listed: 2,
            below_floor: 1,
            software_refused: 1,
        }
    );
    assert_eq!(journal_lines_after(before, GPU_CHANNEL, NO_DRIVER_SAID)?, 1);
    // No realization that makes its backend: blocked all the same, having listed nothing, its
    // refusal in the journal.
    let before = t3dd_journal::newest_sequence();
    assert_eq!(
        reason(&NO_DRIVER)?,
        GpuError::NoUsableAdapter {
            listed: 0,
            below_floor: 0,
            software_refused: 0,
        }
    );
    assert_eq!(journal_lines_after(before, GPU_CHANNEL, NO_DRIVER_SAID)?, 1);
    // Prepared by the host: the module says in its journal what each adapter listed misses, at
    // its rank, and gives the host its reason, whole in the line the host says as it blocks the
    // module.
    let scheduler = scheduler()?;
    let commands = commands()?;
    let start = Start::on(vec![Box::new(values.adapter.clone())]);
    let before = t3dd_journal::newest_sequence();
    let mut host = host_of(&P_MIXED, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    assert_eq!(
        host.board().state_of(crate::MODULE_NAME.0),
        Some(ModuleState::Blocked {
            capability: ADAPTER_CAPABILITY
        })
    );
    let reason = GpuError::NoUsableAdapter {
        listed: 2,
        below_floor: 1,
        software_refused: 1,
    }
    .text()
    .to_string();
    let said = format!("it misses {ADAPTER_CAPABILITY} ({reason}); asked on");
    assert_eq!(journal_lines_after(before, t3dd_module::CHANNEL, &said)?, 1);
    let FloorVerdict::Below { missing, reason } = BELOW else {
        return Err("the adapter of the test is under the floor".into());
    };
    let under = format!(
        "the realization console did not take the adapter rank:0: it misses {missing} ({reason})"
    );
    let software = "the realization d3d12 did not take the adapter rank:0: it runs on the processor, and gpu.adapter.allow_software refuses it";
    assert_eq!(journal_lines_after(before, GPU_CHANNEL, &under)?, 1);
    assert_eq!(journal_lines_after(before, GPU_CHANNEL, software)?, 1);
    // Each verdict followed by the name of its adapter, in a record of its own.
    for named in [
        "the realization console names the adapter rank:0 reference",
        "the realization d3d12 names the adapter rank:0 reference",
    ] {
        assert_eq!(
            journal_lines_after(before, GPU_CHANNEL, named)?,
            1,
            "{named}"
        );
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// A system that lists no adapter: its backend is made all the same.
fn lists_nothing(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    backend_of(Vec::new())
}

/// Used by one test only: the line it counts in the journal, shared by every test of the
/// binary running at once, is written by no other module.
static LISTS_NONE: GpuModule = GpuModule::new(&[realization(lists_nothing)], None);

/// The listings of the backend of `emptied`.
static EMPTIED_LISTED: AtomicUsize = AtomicUsize::new(0);

/// A system kept by a blocked preparation, whose first listing finds an adapter under the
/// floor and every later one nothing: the adapter was taken out.
fn emptied() -> Outcome<Kept> {
    let backend = Changing {
        inner: ReferenceBackend::new(Vec::new()),
        listed: &EMPTIED_LISTED,
        list: |rank, inner| {
            if rank == 0 {
                return Ok(vec![adapter(0x2a, AdapterKind::Discrete, BELOW)]);
            }
            inner.adapters()
        },
    };
    let mut kept = Kept::default();
    kept.put(
        BackendChoice::Vulkan,
        GpuSystem::new(Box::new(backend), None)?,
    );
    Ok(kept)
}

/// What an adapter of the test of the long name misses: a verdict of forty bytes in all.
const LONG_NAME_VERDICT: FloorVerdict = FloorVerdict::Below {
    missing: "gpu.family.test9",
    reason: "the verdict a name keeps",
};

/// The two records of a refused adapter, as the journal kept them: per record, whether a value
/// was dropped, and its values, each text with whether it was cut.
#[derive(Default)]
struct RefusalRecords {
    /// The text that tells the records of this test from any other: the reason of its verdict.
    reason: &'static str,
    /// The name of its adapter, whole.
    name: String,
    verdicts: Vec<(bool, Vec<(String, bool)>)>,
    names: Vec<(bool, Vec<(String, bool)>)>,
}

impl t3dd_journal::JournalSink for RefusalRecords {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let args = entry.message_args();
        let view = args.view();
        let values: Vec<(String, bool)> = view
            .values()
            .map(|value| match value {
                t3dd_base::ArgValue::Text { text, truncated } => (text.to_owned(), truncated),
                t3dd_base::ArgValue::Unsigned(number) => (number.to_string(), false),
                t3dd_base::ArgValue::Name(raw) => (
                    t3dd_collections::NameId::from_raw(raw)
                        .map_or("", t3dd_collections::NameId::text)
                        .to_owned(),
                    false,
                ),
                other => (format!("{other:?}"), false),
            })
            .collect();
        let holds = |text: &str| values.iter().any(|(value, _)| value == text);
        let named = values.iter().any(|(value, _)| *value == self.name);
        if holds(self.reason) {
            self.verdicts.push((view.dropped(), values));
        } else if named && values.len() == 3 {
            self.names.push((view.dropped(), values));
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

#[test]
fn a_long_adapter_name_never_cuts_a_verdict() -> Outcome {
    let FloorVerdict::Below { missing, reason } = LONG_NAME_VERDICT else {
        return Err("the adapter of the test is under the floor".into());
    };
    assert_eq!(missing.len() + reason.len(), 40, "a verdict of forty bytes");
    // The longest name Vulkan writes (256 bytes with its closing zero), past what a text of a
    // record of the journal holds (95 bytes), of characters of two bytes but the last.
    let name = format!("{}x", "\u{e9}".repeat(127));
    assert_eq!(name.len(), 255);
    let mut card = adapter(0x3c, AdapterKind::Discrete, LONG_NAME_VERDICT);
    card.name = t3dd_collections::intern(&name)?;
    let system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![card])), None)?;
    let before = t3dd_journal::newest_sequence();
    say_unchosen(BackendChoice::Vulkan, &system, false);
    // Every record written before is in the history.
    journal_lines_after(before, GPU_CHANNEL, reason)?;
    let mut records = RefusalRecords {
        reason,
        name: name.clone(),
        ..RefusalRecords::default()
    };
    let filter = t3dd_journal::JournalFilter {
        channel: Some(GPU_CHANNEL),
        ..t3dd_journal::JournalFilter::ALL
    };
    t3dd_journal::read_after(before, &filter, &mut records);
    // The verdict, whole: the realization, the rank, what it misses and why, nothing cut.
    let whole = |text: &str| (text.to_owned(), false);
    assert_eq!(
        records.verdicts,
        [(
            false,
            vec![whole("vulkan"), whole("0"), whole(missing), whole(reason)]
        )]
    );
    // The name, in a record of its own after the realization and the rank, whole: the
    // interned name takes one place, its text written by the reader.
    assert_eq!(
        records.names,
        [(false, vec![whole("vulkan"), whole("0"), whole(&name)])]
    );
    Ok(())
}

/// What an adapter of the test of the name past the bound misses, a reason of its own.
const CUT_NAME_VERDICT: FloorVerdict = FloorVerdict::Below {
    missing: "gpu.family.test9",
    reason: "the verdict of a cut name",
};

#[test]
fn an_adapter_name_past_the_name_bound_is_cut_and_kept() -> Outcome {
    let FloorVerdict::Below { reason, .. } = CUT_NAME_VERDICT else {
        return Err("the adapter of the test is under the floor".into());
    };
    // Three hundred bytes of characters of two bytes, past `name.max_bytes` at its default.
    let name = "\u{e9}".repeat(150);
    assert_eq!(name.len(), 300);
    let max_bytes = usize::try_from(t3dd_collections::DEFAULT_NAME_MAX_BYTES)?;
    assert!(name.len() > max_bytes);
    // Cut at a boundary of a character, the mark of the cut counted in the bound: the
    // characters whole, then the mark, never past the bound.
    let interned = intern_adapter_name(&name)?;
    let whole = "\u{e9}".repeat(126);
    let cut = format!("{whole}\u{2026}");
    assert_eq!(interned.text(), cut);
    assert_eq!(cut.len(), 255);
    assert!(cut.len() <= max_bytes);
    // Its adapter is listed by the system and named in the line of its refusal.
    let mut card = adapter(0x3d, AdapterKind::Discrete, CUT_NAME_VERDICT);
    card.name = interned;
    let system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![card])), None)?;
    assert_eq!(
        system
            .adapters()
            .iter()
            .map(|listed| listed.name.text())
            .collect::<Vec<_>>(),
        [cut.as_str()]
    );
    let before = t3dd_journal::newest_sequence();
    say_unchosen(BackendChoice::Vulkan, &system, false);
    journal_lines_after(before, GPU_CHANNEL, reason)?;
    let mut records = RefusalRecords {
        reason,
        name: cut.clone(),
        ..RefusalRecords::default()
    };
    let filter = t3dd_journal::JournalFilter {
        channel: Some(GPU_CHANNEL),
        ..t3dd_journal::JournalFilter::ALL
    };
    t3dd_journal::read_after(before, &filter, &mut records);
    let whole = |text: &str| (text.to_owned(), false);
    assert_eq!(
        records.names,
        [(false, vec![whole("vulkan"), whole("0"), whole(&cut)])]
    );
    Ok(())
}

#[test]
fn a_realization_that_lists_no_adapter_says_so() -> Outcome {
    let values = Values::default();
    // Its backend made, or its system kept and read again, the realization lists nothing: the
    // module is blocked, having listed nothing, and says so once in its journal, as one whose
    // backend is not made.
    let said = format!("the realization vulkan lists no adapter: {NONE_LISTED}");
    for (case, kept) in [("made", Kept::default()), ("kept", emptied()?)] {
        let before = t3dd_journal::newest_sequence();
        let Err(Unopened::Blocked { reason, .. }) = open_here(&LISTS_NONE, &values, None, kept)
        else {
            return Err(format!("{case}: a realization that lists nothing blocks").into());
        };
        assert_eq!(
            reason,
            GpuError::NoUsableAdapter {
                listed: 0,
                below_floor: 0,
                software_refused: 0,
            },
            "{case}"
        );
        assert_eq!(
            journal_lines_after(before, GPU_CHANNEL, &said)?,
            1,
            "{case}"
        );
    }
    Ok(())
}

#[test]
fn a_world_that_does_not_declare_the_state_refuses_the_module() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    // The module declares the type of its state; a world whose types were frozen without it,
    // by a facade that did not pass the declared resources, refuses the installation: the
    // module stays off and places nothing.
    let mut host = host_of(&P_OPENS, &Start::on(Vec::new()), &scheduler, &commands)?;
    let mut world = empty_world()?;
    let before = t3dd_journal::newest_sequence();
    let installation = installed(&mut host, &mut world);
    assert!(installation.is_err());
    // Refused for that cause: the world does not know the type of the state.
    let said = format!(
        "the installation of the module gpu failed ({})",
        t3dd_ecs::codes::UNKNOWN_TYPE.as_str()
    );
    assert_eq!(journal_lines_after(before, t3dd_module::CHANNEL, &said)?, 1);
    assert_eq!(
        host.board().state_of(crate::MODULE_NAME.0),
        Some(ModuleState::Off)
    );
    assert!(world.resource::<GpuState>().is_err());
    assert!(given(&host).is_empty());
    scheduler.stop();
    Ok(())
}

static EMPTY: GpuModule = GpuModule::new(&[], None);
static P_EMPTY: PresentModule = present(&EMPTY);
static REFERENCE_ONLY: GpuModule = GpuModule::new(&[], Some(REFERENCE_REALIZATION));
static P_REFERENCE_ONLY: PresentModule = present(&REFERENCE_ONLY);

#[test]
fn a_pool_bound_under_its_reservoirs_refuses_the_preparation() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let reference = || -> Box<dyn SettingSetValue> {
        Box::new(GpuSettings {
            backend: BackendChoice::Reference,
            ..GpuSettings::default()
        })
    };
    // One reserve a queue, under the places of the reservoirs, of the surfaces and of the
    // reserves of `gpu.pools.image_cases` parts: refused before any realization opens, by the
    // name of the setting and its lowest admitted value.
    let start = Start::on(vec![
        reference(),
        choosing("auto"),
        Box::new(GpuPoolSettings {
            max_per_queue: 1,
            ..GpuPoolSettings::default()
        }),
    ]);
    let Err(error) = host_of(&P_REFERENCE_ONLY, &start, &scheduler, &commands) else {
        panic!("a bound under the reservoirs refuses the preparation");
    };
    let said = error.to_string();
    assert!(said.contains("gpu.setting_out_of_range"), "{said}");
    // The refusal the preparation gives names the setting and the lowest value admitted.
    let values = Values {
        tapes: TapeOptions {
            pools: GpuPoolSettings {
                max_per_queue: 1,
                ..GpuPoolSettings::default()
            },
            ..TapeOptions::default()
        },
        ..Values::default()
    };
    let pools = &values.tapes.pools;
    let images = u64::from(values.objects.flight.images_in_flight_capacity);
    let floor = (u64::from(pools.spare) + u64::from(pools.background))
        * u64::from(pools.max_growth_factor)
        + u64::from(values.surfaces.surface.max) * images
        + images * u64::from(pools.image_cases);
    assert!(matches!(
        values.device_options(),
        Err(GpuError::SettingOutOfRange {
            key: GpuPoolSettings::MAX_PER_QUEUE_NAME,
            value: 1,
            lowest,
            ..
        }) if lowest == floor
    ));
    // The defaults prepare the module on the reference.
    let start = Start::on(vec![reference(), choosing("auto")]);
    let mut host = host_of(&P_REFERENCE_ONLY, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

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
    // Each refusal says what the binary holds and advises from it, never what just failed.
    let refused = |module: &GpuModule, asked| module.tried(asked).err().map(|e| e.to_string());
    let auto_empty = refused(&EMPTY, BackendChoice::Auto);
    let auto_reference = refused(&REFERENCE_ONLY, BackendChoice::Auto);
    assert_eq!(
        auto_empty.as_deref(),
        Some(
            "gpu.backend_absent: no realization of its platform is in this binary, and auto takes only those; this binary holds: none; choose a binary that holds the realization of its platform"
        )
    );
    assert_eq!(
        auto_reference.as_deref(),
        Some(
            "gpu.backend_absent: no realization of its platform is in this binary, and auto takes only those; this binary holds: reference; choose gpu.backend = reference, or a binary that holds the realization of its platform"
        )
    );
    assert_eq!(
        refused(&REFERENCE_ONLY, BackendChoice::Metal).as_deref(),
        Some(
            "gpu.backend_absent: the realization metal is not in this binary; this binary holds: reference; choose gpu.backend = reference, or a binary that holds metal"
        )
    );
    // A binary that holds a realization of its platform advises `auto` for a named value.
    assert_eq!(
        refused(&OPENS, BackendChoice::Metal).as_deref(),
        Some(
            "gpu.backend_absent: the realization metal is not in this binary; this binary holds: vulkan; choose gpu.backend = auto or vulkan, or a binary that holds metal"
        )
    );
    for text in [auto_empty, auto_reference].into_iter().flatten() {
        assert!(!text.contains("gpu.backend = auto"), "{text}");
    }
    // The one it holds opens, on its one adapter, which runs on the processor.
    let start = Start::on(vec![asking(BackendChoice::Reference), choosing("auto")]);
    let mut host = host_of(&P_REFERENCE_ONLY, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    let said = status(ctx.world)?;
    assert_eq!(said.realization, "reference");
    assert_eq!(said.adapter, REFERENCE_ADAPTER.to_string());
    let listed = adapters_listed(ctx.world)?;
    let kinds: Vec<(&str, &str)> = listed
        .iter()
        .map(|entry| (entry.kind.as_str(), entry.floor.as_str()))
        .collect();
    assert_eq!(kinds, [("software", "meets")]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    // The adapters on the processor refused, the rule of `auto` finds none: blocked by its
    // name.
    let start = Start::on(vec![
        asking(BackendChoice::Reference),
        Box::new(GpuAdapterSettings {
            choice: String::from("auto"),
            allow_software: false,
        }),
    ]);
    let mut host = host_of(&P_REFERENCE_ONLY, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    assert_eq!(
        host.board().state_of(crate::MODULE_NAME.0),
        Some(ModuleState::Blocked {
            capability: "gpu.adapter"
        })
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The times `made_headless` made its backend: the module of the host without a window that
/// holds it must make none.
static HEADLESS_MADE: AtomicUsize = AtomicUsize::new(0);

/// A card at the floor, its making counted for the host without a window.
fn made_headless(options: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    HEADLESS_MADE.fetch_add(1, Ordering::Relaxed);
    card_and_old_card(options)
}

/// The times `made_off` made its backend: the module switched off that holds it must make
/// none.
static OFF_MADE: AtomicUsize = AtomicUsize::new(0);

/// A card at the floor, its making counted for the module switched off.
fn made_off(options: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    OFF_MADE.fetch_add(1, Ordering::Relaxed);
    card_and_old_card(options)
}

static HEADLESS: GpuModule = GpuModule::new(&[realization(made_headless)], None);
static P_HEADLESS: PresentModule = present(&HEADLESS);
static STAYS_OFF: GpuModule = GpuModule::new(&[realization(made_off)], None);
static P_STAYS_OFF: PresentModule = present(&STAYS_OFF);

/// Fixed (structure): the service points the test of the module off serves.
const OFF_SERVICE_POINTS: usize = 1_000;

#[test]
fn gpu_off_costs_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let threads = scheduler.thread_list().len();
    let start = Start {
        on: false,
        ..Start::on(Vec::new())
    };
    let mut host = host_of(&P_STAYS_OFF, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    let counted = allocations_of!(|| {
        for _ in 0..OFF_SERVICE_POINTS {
            serve_point(&mut host, &mut ctx);
        }
    });
    // Chosen and off: no allocation at its service points, no backend made (a thread of the
    // layer is opened by a backend or its device, so none either), no thread asked of the
    // scheduler, no state in the world, no capability, no fact.
    assert_eq!(counted, 0);
    assert_eq!(
        host.board().state_of(crate::MODULE_NAME.0),
        Some(ModuleState::Off)
    );
    assert_eq!(OFF_MADE.load(Ordering::Relaxed), 0);
    assert_eq!(scheduler.thread_list().len(), threads);
    assert!(ctx.world.resource::<GpuState>().is_err());
    assert!(given(&host).is_empty());
    let published = facts_of(&host);
    assert_eq!(published.len(), 0);
    scheduler.stop();
    Ok(())
}

#[test]
fn a_host_without_a_window_under_none_withholds_the_gpu() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let start = Start::headless_none();
    let mut host = host_of(&P_HEADLESS, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    // Installed, not blocked; no backend made, no device; the capability withheld.
    assert_eq!(
        host.board().state_of(crate::MODULE_NAME.0),
        Some(ModuleState::On)
    );
    assert_eq!(HEADLESS_MADE.load(Ordering::Relaxed), 0);
    assert_eq!(status(ctx.world)?.state, "off");
    assert!(given(&host).is_empty());
    // No fact of a device that is not.
    let published = facts_of(&host);
    assert_eq!(published.members(facts::GPU_FACTS).count(), 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// Fixed (format): a family of its own, the name of no generation of API.
const OWN_FAMILY: &str = "own_family";

/// Two cards and an adapter on the processor; one card under the floor. The card the module
/// opens has a family of its own.
fn two_cards_and_the_processor(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    let mut opened = adapter(0x1f, AdapterKind::Discrete, FloorVerdict::Meets);
    opened.profile.family = OWN_FAMILY;
    backend_of(vec![
        opened,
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
        let published = facts_of(&host);
        let names: Vec<&str> = published
            .members(facts::GPU_FACTS)
            .map(|(name, _)| name)
            .collect();
        // Every fact of the table, named once.
        assert_eq!(names.len(), gpu_fact_count(), "{names:?}");
        let fact = |name| published.get(name).clone();
        // The adapters `auto` may take: at the floor, on the processor only where allowed.
        assert_eq!(
            fact(GPU_ADAPTER_COUNT),
            FactValue::Unsigned(count),
            "{allow_software}"
        );
        // The generation spoken under the reference backend, and the family of the card, each
        // its own.
        assert_eq!(fact(GPU_API), FactValue::Text("reference".into()));
        assert_eq!(fact(GPU_FAMILY), FactValue::Text(OWN_FAMILY.into()));
        assert_eq!(fact(GPU_UNIFIED_MEMORY), FactValue::Bool(true));
        assert_eq!(fact(GPU_TILE_BASED), FactValue::Bool(false));
        // Under Direct3D 12 only: published absent.
        assert_eq!(fact(GPU_RENDER_PASS_TIER), FactValue::Absent);
        // The asynchronous compute is never presumed; mesh and rays take their native paths.
        assert_eq!(fact(GPU_QUEUE_ASYNC_NATIVE), FactValue::Bool(false));
        assert_eq!(fact(GPU_MESH), FactValue::Bool(true));
        assert_eq!(fact(GPU_RAYS), FactValue::Bool(true));
        // The card carries every level: the rule of `gpu.indirect.max_level` caps it.
        assert_eq!(
            fact(GPU_INDIRECT_LEVEL),
            FactValue::Unsigned(u64::from(INDIRECT_MAX_LEVEL_RULE_CAP))
        );
        assert_eq!(
            fact(GPU_MEMORY_BUDGET_BYTES),
            FactValue::Unsigned(SIMULATED_BUDGET_BYTES)
        );
        assert_eq!(
            fact(GPU_MEMORY_DEVICE_BYTES),
            FactValue::Unsigned(SIMULATED_BUDGET_BYTES)
        );
    }
    scheduler.stop();
    Ok(())
}

/// A card of the column of Metal that carries Metal 4.
fn metal4_card(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    let mut card = adapter(0x1f, AdapterKind::Discrete, FloorVerdict::Meets);
    card.profile = simulated_profile(ApiFamily::Metal, ALL_LINKS);
    card.driver.api = GpuApiLevel::Metal4;
    backend_of(vec![card])
}

static SPEAKS: GpuModule = GpuModule::new(
    &[Realization {
        backend: BackendChoice::Metal,
        make: metal4_card,
    }],
    None,
);
static P_SPEAKS: PresentModule = present(&SPEAKS);

#[test]
fn the_generation_spoken_is_not_the_one_the_adapter_carries() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let start = Start::on(vec![Box::new(GpuMetalSettings {
        api: MetalApi::Metal3,
    })]);
    let mut host = host_of(&P_SPEAKS, &start, &scheduler, &commands)?;
    let mut world = new_world(&host)?;
    let mut ctx = installed(&mut host, &mut world)?;
    // Asked to speak Metal 3, the device speaks it: the fact and the status say it, and the
    // list of the adapters still says what the card carries.
    let published = facts_of(&host);
    assert_eq!(published.get(GPU_API), &FactValue::Text("metal3".into()));
    assert_eq!(status(ctx.world)?.api, "metal3");
    let listed = adapters_listed(ctx.world)?;
    assert_eq!(listed[0].api, "metal4");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The host of `present` and the registry of its commands, the board of the host published
/// with it, as the facade builds them; the host has the capabilities `capabilities`.
fn host_with_commands(
    present: &'static PresentModule,
    start: &Start,
    scheduler: &Scheduler,
    capabilities: Capabilities,
) -> Outcome<(ModuleHost, Arc<Registry>)> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[present],
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    )?;
    let mut builder = test_registry_builder(
        NO_MODULES,
        HostFacts {
            capabilities,
            ..HostFacts::for_tests()
        },
    );
    builder.add_set(&commands::SET)?;
    builder.add_set(&commands::memory::SET)?;
    builder.add_set(&commands::pipeline::SET)?;
    builder.add_set(&commands::read::SET)?;
    builder.publish(Box::new(host.board()))?;
    let registry = Arc::new(builder.freeze()?);
    prepare(&mut host, start, scheduler, &registry, clock)?;
    Ok((host, registry))
}

/// `present` hosted with the commands of the module (`host_with_commands`), its module installed
/// in a new world, and a gate opened on its registry: the host, the registry, the world and the
/// gate, in the order they were made.
fn gated_host(
    present: &'static PresentModule,
    start: &Start,
    scheduler: &Scheduler,
    capabilities: Capabilities,
) -> Outcome<(ModuleHost, Arc<Registry>, World, CommandGate)> {
    let (mut host, registry) = host_with_commands(present, start, scheduler, capabilities)?;
    let mut world = new_world(&host)?;
    installed(&mut host, &mut world)?;
    let gate = CommandGate::open(&registry)?;
    Ok((host, registry, world, gate))
}

/// The times the backend of `growing` listed its adapters.
static GROWING_LISTED: AtomicUsize = AtomicUsize::new(0);

/// Fixed (format): what the backend of `growing` cannot list from its third listing on.
const LISTING_OBJECT: &str = "the list of the adapters of the test";

/// A backend whose first listing finds one card, its second a second card too, and every later
/// one is refused.
fn growing(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    Ok(Box::new(Changing {
        inner: ReferenceBackend::new(vec![
            adapter(0x1f, AdapterKind::Discrete, FloorVerdict::Meets),
            adapter(0x3c, AdapterKind::Discrete, FloorVerdict::Meets),
        ]),
        listed: &GROWING_LISTED,
        list: |rank, inner| {
            let mut listed = inner.adapters()?;
            match rank {
                0 => listed.truncate(1),
                1 => {}
                _ => {
                    return Err(GpuError::NativeRefused {
                        object: LISTING_OBJECT,
                    });
                }
            }
            Ok(listed)
        },
    }))
}

static SERVES: GpuModule = GpuModule::new(&[realization(growing)], None);
static P_SERVES: PresentModule = present(&SERVES);

#[test]
fn the_commands_of_the_module_enter_the_registry() -> Outcome {
    let scheduler = scheduler()?;
    let (_host, registry) = host_with_commands(
        &P_OPENS,
        &Start::on(Vec::new()),
        &scheduler,
        Capabilities::GPU,
    )?;
    for (name, plan, needs_gpu) in [
        (GpuStatusCommand::NAME, false, false),
        (GpuAdapterListCommand::NAME, false, true),
        (GpuAdapterRereadCommand::NAME, true, true),
        (GpuCapabilityListCommand::NAME, false, true),
        (GpuCapabilityGetCommand::NAME, false, true),
        (GpuQueueWaitCommand::NAME, false, true),
        (GpuResourceReadCommand::NAME, false, true),
        (GpuTextureExportCommand::NAME, true, true),
    ] {
        let decl = registry
            .find(name)
            .and_then(|id| registry.decl(id))
            .ok_or_else(|| format!("{name} is declared"))?;
        assert_eq!(decl.plan.is_some(), plan, "{name}: its plan");
        assert_eq!(
            decl.requires.contains(Capabilities::GPU),
            needs_gpu,
            "{name}: the capability gpu"
        );
        assert!(!decl.examples.is_empty(), "{name}: an example");
    }
    scheduler.stop();
    Ok(())
}

#[test]
fn the_commands_read_the_state_of_the_module() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, _registry, mut world, mut gate) = gated_host(
        &P_OPENS,
        &Start::on(Vec::new()),
        &scheduler,
        Capabilities::GPU,
    )?;
    let mut ctx = ServiceContext::main(&mut world);
    let said: GpuStatus = gate.result(ctx.world, GpuStatusCommand::NAME, "{}")?;
    assert_eq!(
        (
            said.state.as_str(),
            said.realization.as_str(),
            said.api.as_str()
        ),
        ("open", "vulkan", "reference")
    );
    assert_eq!(said.adapter, "id:1f");
    // Every adapter, under the floor with what it misses, each as the choice takes it.
    let listed: AdapterList = gate.result(ctx.world, GpuAdapterListCommand::NAME, "{}")?;
    let seen: Vec<(&str, &str, &str, bool)> = listed
        .adapters
        .iter()
        .map(|entry| {
            (
                entry.id.as_str(),
                entry.rank.as_str(),
                entry.missing.as_str(),
                entry.opened,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("id:1f", "rank:0", "", true),
            ("id:2a", "rank:1", "gpu.family.apple7", false)
        ]
    );
    // Each capability of the table, and the blocked ones alone when asked.
    let every: CapabilityList = gate.result(ctx.world, GpuCapabilityListCommand::NAME, "{}")?;
    assert_eq!(every.capabilities.len(), Technique::COUNT);
    assert_eq!(every.indirect_level, INDIRECT_MAX_LEVEL_RULE_CAP);
    let blocked: CapabilityList = gate.result(
        ctx.world,
        GpuCapabilityListCommand::NAME,
        r#"{"filter":"blocked"}"#,
    )?;
    assert!(!blocked.capabilities.is_empty());
    assert!(
        blocked
            .capabilities
            .iter()
            .all(|entry| entry.state == "blocked" && !entry.reason.is_empty())
    );
    assert!(blocked.capabilities.len() < every.capabilities.len());
    // A state the table does not have is refused before it is read.
    let unknown = gate.answer(
        ctx.world,
        CallRequest::json(GpuCapabilityListCommand::NAME, r#"{"filter":"nothing"}"#),
    )?;
    assert_eq!(
        unknown.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS)
    );
    // One capability, and what may force it.
    let binding: CapabilityEntry = gate.result(
        ctx.world,
        GpuCapabilityGetCommand::NAME,
        r#"{"name":"binding"}"#,
    )?;
    assert_eq!(binding.state, "taken");
    assert_eq!(binding.path, "descriptor_heap");
    assert_eq!(binding.forced_by, Technique::Binding.row().forced_by);
    let unknown = gate.answer(
        ctx.world,
        CallRequest::json(GpuCapabilityGetCommand::NAME, r#"{"name":"nothing"}"#),
    )?;
    assert_eq!(unknown.error_code(), Some(t3dd_command::codes::NOT_FOUND));
    // The longest name of the table is taken; one byte more is refused before it is looked
    // for.
    let longest = Technique::ALL
        .into_iter()
        .map(Technique::name)
        .max_by_key(|name| name.len())
        .ok_or("the table names its capabilities")?;
    let named = |name: &str| format!(r#"{{"name":"{name}"}}"#);
    let entry: CapabilityEntry =
        gate.result(ctx.world, GpuCapabilityGetCommand::NAME, &named(longest))?;
    assert_eq!(entry.name, longest);
    let longer = gate.answer(
        ctx.world,
        CallRequest::json(
            GpuCapabilityGetCommand::NAME,
            &named(&format!("{longest}x")),
        ),
    )?;
    assert_eq!(
        longer.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS)
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

#[test]
fn reread_twice_before_serve_is_done_by_the_second() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, _registry, mut world, mut gate) = gated_host(
        &P_SERVES,
        &Start::on(Vec::new()),
        &scheduler,
        Capabilities::GPU,
    )?;
    let mut ctx = ServiceContext::main(&mut world);
    let published = facts_of(&host);
    assert_eq!(published.get(GPU_ADAPTER_COUNT), &FactValue::Unsigned(1));
    // Asked twice: each answer at once, pending, with its own number; the reading waits for
    // the service of the module.
    for number in [1, 2] {
        let asked: RereadResult = gate.result(ctx.world, GpuAdapterRereadCommand::NAME, "{}")?;
        assert_eq!(
            asked,
            RereadResult {
                pending: true,
                reread: number
            }
        );
    }
    let before: AdapterList = gate.result(ctx.world, GpuAdapterListCommand::NAME, "{}")?;
    assert_eq!(before.adapters.len(), 1);
    assert_eq!(before.last_reread, 0);
    // Served: one reading does both, the change said, the count published again.
    let served = serve_point(&mut host, &mut ctx);
    assert_eq!(served.served, 1);
    let after: AdapterList = gate.result(ctx.world, GpuAdapterListCommand::NAME, "{}")?;
    assert_eq!(after.adapters.len(), 2);
    assert_eq!(after.last_reread, 2);
    assert_eq!(after.last_change.added, ["id:3c"]);
    assert!(after.last_change.removed.is_empty());
    let published = facts_of(&host);
    assert_eq!(published.get(GPU_ADAPTER_COUNT), &FactValue::Unsigned(2));
    // Nothing asked, nothing read: the service is not asked again.
    let served = serve_point(&mut host, &mut ctx);
    assert_eq!(served.served, 0);
    assert_eq!(GROWING_LISTED.load(Ordering::Relaxed), 2);
    // A reading refused: the list kept, the refusal said, and no change said that did not
    // happen.
    let asked: RereadResult = gate.result(ctx.world, GpuAdapterRereadCommand::NAME, "{}")?;
    serve_point(&mut host, &mut ctx);
    let refused: AdapterList = gate.result(ctx.world, GpuAdapterListCommand::NAME, "{}")?;
    assert_eq!(refused.last_reread, asked.reread);
    assert_eq!(refused.adapters.len(), 2);
    assert_eq!(refused.last_change.refused, codes::NATIVE_REFUSED.as_str());
    assert!(refused.last_change.added.is_empty());
    assert!(refused.last_change.removed.is_empty());
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// The refusal `envelope` carries: its code, its text and the command it advises.
fn refusal_of(envelope: &Envelope) -> Option<(t3dd_base::ErrorCode, String, Option<&'static str>)> {
    envelope.error.as_ref().map(|error| {
        let message = &error.0.message;
        (
            error.code(),
            message.to_string(),
            message.template().hint_command,
        )
    })
}

#[test]
fn the_commands_say_why_they_cannot_answer() -> Outcome {
    let scheduler = scheduler()?;
    // Blocked: the status says it and what the module misses. The kind of host gives no `gpu`:
    // the module gives it once on, and a command it allows while it is not on is never refused
    // for it.
    let (mut host, registry, mut world, mut gate) = gated_host(
        &P_WAITS,
        &Start::on(Vec::new()),
        &scheduler,
        Capabilities::NONE,
    )?;
    let mut ctx = ServiceContext::main(&mut world);
    let said: GpuStatus = gate.result(ctx.world, GpuStatusCommand::NAME, "{}")?;
    assert_eq!(
        (said.state.as_str(), said.detail.as_str()),
        ("blocked", "gpu.adapter")
    );
    // Where the verdict of each adapter is read; no version of the system, no identity holding
    // one.
    assert_eq!(said.hint_command, JOURNAL_READ);
    assert_eq!(said.os_version, "");
    // Blocked, the commands that read the adapters say where their verdicts are, and how to
    // read them again.
    let readers = [
        (GpuAdapterListCommand::NAME, "{}"),
        (GpuAdapterRereadCommand::NAME, "{}"),
        (GpuCapabilityListCommand::NAME, "{}"),
        (GpuCapabilityGetCommand::NAME, r#"{"name":"binding"}"#),
    ];
    for (name, args) in readers {
        let refused = gate.answer(ctx.world, CallRequest::json(name, args))?;
        assert_eq!(
            refusal_of(&refused),
            Some((
                t3dd_command::codes::UNAVAILABLE,
                String::from(
                    "the module gpu is blocked, no adapter it may open: the verdict of each adapter is in the journal, channel gpu; to read the adapters again, turn the module off and on"
                ),
                Some(JOURNAL_READ)
            )),
            "{name}"
        );
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    // Stopped, the board saying it off and the gate of the commands not yet: the status and
    // the commands that read the adapters say where a switch-on that failed is.
    let off = (
        t3dd_command::codes::MODULE_OFF,
        String::from(
            "the module gpu is off: a switch-on that failed is in the journal with its code, channel module; error.list says what to do with the code",
        ),
        Some(JOURNAL_READ),
    );
    let every = [(GpuStatusCommand::NAME, "{}")].into_iter().chain(readers);
    for (name, args) in every.clone() {
        let refused = gate.answer(ctx.world, CallRequest::json(name, args))?;
        assert_eq!(refusal_of(&refused), Some(off.clone()), "{name}");
    }
    // Switched off at the gate too: the gate lets the five through, and each gives the same
    // text, never the answer of the gate, which knows nothing of a switch-on that failed.
    registry.set_module_on(crate::MODULE_NAME.0, false);
    for (name, args) in every {
        let refused = gate.answer(ctx.world, CallRequest::json(name, args))?;
        assert_eq!(refusal_of(&refused), Some(off.clone()), "{name}");
    }
    // A host without the capability gpu: what needs a device is refused by its mode; the status
    // answers.
    let start = Start::headless_none();
    let (mut host, _registry, mut world, mut gate) =
        gated_host(&P_OPENS, &start, &scheduler, Capabilities::NONE)?;
    let mut ctx = ServiceContext::main(&mut world);
    for name in [
        GpuAdapterListCommand::NAME,
        GpuAdapterRereadCommand::NAME,
        GpuCapabilityListCommand::NAME,
    ] {
        let refused = gate.answer(ctx.world, CallRequest::json(name, "{}"))?;
        assert_eq!(
            refused.error_code(),
            Some(t3dd_command::codes::UNSUPPORTED_IN_MODE),
            "{name}"
        );
    }
    let said: GpuStatus = gate.result(ctx.world, GpuStatusCommand::NAME, "{}")?;
    assert_eq!(said.state, "off");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

/// Fixed (format): the command whose dry run is tried.
const REREAD: &str = GpuAdapterRereadCommand::NAME;

/// A call of `gpu.adapter.reread`, without arguments.
fn reread_request() -> CallRequest<'static> {
    CallRequest::json(REREAD, "{}")
}

/// The answers of a call of `gpu.adapter.reread` through `gate` and of its dry run, on `world`.
fn reread_and_dry_run(gate: &mut CommandGate, world: &mut World) -> Outcome<(Envelope, Envelope)> {
    let called = gate.answer(world, reread_request())?;
    let dry = gate.answer(world, reread_request().dry_run())?;
    Ok((*called, *dry))
}

#[test]
fn a_dry_reread_refuses_as_the_call() -> Outcome {
    let scheduler = scheduler()?;
    // Open: the dry run answers its plan, and asks no reading: neither the service of the
    // module, nor a number, which the first call made after it still gets.
    let (mut host, _registry, mut world, mut gate) = gated_host(
        &P_OPENS,
        &Start::on(Vec::new()),
        &scheduler,
        Capabilities::GPU,
    )?;
    let mut ctx = ServiceContext::main(&mut world);
    let planned = gate.answer(ctx.world, reread_request().dry_run())?;
    let served = serve_point(&mut host, &mut ctx).served;
    let called: RereadResult = gate.result(ctx.world, REREAD, "{}")?;
    assert_eq!(called.reread, 1);
    assert_eq!(served, 0);
    assert_eq!(planned.status, Status::Done, "{:?}", planned.error);
    assert!(planned.result_as::<Plan>().is_some());
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    // Blocked: the dry run refuses as the call does, by the same code, text and advice.
    let (mut host, registry, mut world, mut gate) = gated_host(
        &P_WAITS,
        &Start::on(Vec::new()),
        &scheduler,
        Capabilities::GPU,
    )?;
    let mut ctx = ServiceContext::main(&mut world);
    let (called, dry) = reread_and_dry_run(&mut gate, ctx.world)?;
    assert_eq!(called.error_code(), Some(t3dd_command::codes::UNAVAILABLE));
    assert_eq!(refusal_of(&dry), refusal_of(&called));
    // Off: the same.
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    let (called, dry) = reread_and_dry_run(&mut gate, ctx.world)?;
    assert_eq!(called.error_code(), Some(t3dd_command::codes::MODULE_OFF));
    assert_eq!(refusal_of(&dry), refusal_of(&called));
    // Off at the gate too: the same, the text of the module still.
    registry.set_module_on(crate::MODULE_NAME.0, false);
    let (gated, dry) = reread_and_dry_run(&mut gate, ctx.world)?;
    assert_eq!(refusal_of(&gated), refusal_of(&called));
    assert_eq!(refusal_of(&dry), refusal_of(&called));
    scheduler.stop();
    Ok(())
}

/// What the journal says when the open device refuses a threshold of its own allocations.
const THRESHOLD_REFUSED_SAID: &str = "refused by the open device";

#[test]
fn a_memory_setting_changed_while_running_reaches_the_device() -> Outcome {
    let opened = open_here(&OPENS, &Values::default(), None, Kept::default())
        .map_err(|_| "the device opens")?;
    let device = &opened.device;
    let realization: &ReferenceDevice = device
        .realization()
        .downcast_ref()
        .ok_or("a device of the reference backend")?;
    // The threshold of an allocation of its own, set: taken at once.
    let set = device.objects.dedicated_min_bytes() + 1;
    let heap = GpuHeapSettings {
        dedicated_min_bytes: Some(set),
        ..GpuHeapSettings::default()
    };
    carry_memory_setting(device, &heap);
    assert_eq!(device.objects.dedicated_min_bytes(), set);
    // A share the device refuses: the former threshold kept, and said.
    let refused = GpuHeapSettings {
        dedicated_min_bytes: None,
        dedicated_min_permille: *GpuHeapSettings::DEDICATED_MIN_PERMILLE_RANGE.start() - 1,
        ..GpuHeapSettings::default()
    };
    let sequence = t3dd_journal::newest_sequence();
    carry_memory_setting(device, &refused);
    assert_eq!(device.objects.dedicated_min_bytes(), set);
    assert_eq!(
        journal_lines_after(sequence, GPU_CHANNEL, THRESHOLD_REFUSED_SAID)?,
        1
    );
    // The thresholds of the pressure: half the budget in use is normal under the defaults,
    // critical once the thresholds come under it, from the next service point on.
    device.serve_objects();
    let status = device.memory_status();
    let used = status.used_bytes.unwrap_or(status.taken_bytes);
    assert!(used > 0, "the device holds memory of its own");
    realization.set_budget(used * 2);
    device.serve_objects();
    assert_eq!(device.memory_status().pressure, MemoryPressure::Normal);
    let lowered = GpuMemorySettings {
        warning_permille: *GpuMemorySettings::WARNING_PERMILLE_RANGE.start(),
        critical_permille: *GpuMemorySettings::CRITICAL_PERMILLE_RANGE.start(),
        ..GpuMemorySettings::default()
    };
    carry_memory_setting(device, &lowered);
    device.serve_objects();
    assert_eq!(device.memory_status().pressure, MemoryPressure::Critical);
    // The page of the resources listed: opened with its default, then taken at once.
    assert_eq!(device.list_limit(), GpuMemorySettings::default().list_limit);
    let paged = GpuMemorySettings {
        list_limit: *GpuMemorySettings::LIST_LIMIT_RANGE.start(),
        ..GpuMemorySettings::default()
    };
    carry_memory_setting(device, &paged);
    assert_eq!(device.list_limit(), paged.list_limit);
    // A set that takes effect elsewhere changes nothing of the device.
    carry_memory_setting(device, &GpuSettings::default());
    assert_eq!(device.objects.dedicated_min_bytes(), set);
    Ok(())
}

/// Where each making of `noted_where` ran: the name of its thread and its class read back.
static MADE_ON: Mutex<Vec<(Option<String>, ReadBack)>> = Mutex::new(Vec::new());

/// A card at the floor, the thread that makes it noted with its class.
fn noted_where(options: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    let thread = std::thread::current();
    MADE_ON.locked().push((
        thread.name().map(str::to_owned),
        t3dd_topology::current_thread_class(),
    ));
    card_and_old_card(options)
}

static NOTES_WHERE: GpuModule = GpuModule::new(&[realization(noted_where)], None);
static P_NOTES_WHERE: PresentModule = present(&NOTES_WHERE);

/// A realization whose making panics, on whatever thread makes it.
fn panics_when_made(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    panic!("the making of the realization panics on purpose")
}

static PANICS: GpuModule = GpuModule::new(&[realization(panics_when_made)], None);
static P_PANICS: PresentModule = present(&PANICS);

/// The scheduler of the tests whose workers of service are posed `service` and whose waited
/// class is `waited`, at most `dedicated` dedicated threads when given, those of the tests
/// otherwise: a preparation its workers play, with no help of the thread that waits for it, runs
/// at `service`.
fn scheduler_with(
    service: ThreadClass,
    waited: ThreadClass,
    dedicated: Option<u32>,
) -> Outcome<Scheduler> {
    let base = t3dd_tasks::test_support::test_config();
    let config = t3dd_tasks::SchedulerConfig {
        service_class: Some(service),
        waited_class: waited,
        max_dedicated_threads: dedicated.unwrap_or(base.max_dedicated_threads),
        ..base
    };
    Ok(Scheduler::start(
        &config,
        &CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?,
    )?)
}

/// `the_device_opens_on_its_thread_at_its_class` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` of docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md): on a machine of one
/// level and without a waited worker, on purpose (the scheduler of the tests has none), the
/// preparation is played by a worker of service, as when no waited worker is free; the device opens on the thread `t3dd-gpu-open`, at the higher
/// of `task.waited_class` and the class of that worker, where the class reads back: a worker at
/// `economy` opens at the waited class, `standard` or `prompt`; a worker at `prompt`, above a
/// waited class `standard` as the conductor that helps the launch is, opens at `prompt`, never
/// lower. Faults seen failing: the opening on the thread of the preparation
/// (`t3dd-service-<n>`, read back `economy`); the thread at the waited class alone (read back
/// `standard` for the worker at `prompt`).
#[test]
fn the_device_opens_on_its_thread_at_its_class() -> Outcome {
    use ThreadClass::{Economy, Prompt, Standard};
    let commands = commands()?;
    for (service, waited, expected) in [
        (Economy, Standard, Standard),
        (Economy, Prompt, Prompt),
        (Prompt, Standard, Prompt),
    ] {
        let scheduler = scheduler_with(service, waited, None)?;
        let host = host_of(
            &P_NOTES_WHERE,
            &Start::on(Vec::new()),
            &scheduler,
            &commands,
        )?;
        let made: Vec<_> = MADE_ON.locked().drain(..).collect();
        assert_eq!(made.len(), 1, "{made:?}");
        let (name, class) = &made[0];
        assert_eq!(name.as_deref(), Some(OPEN_THREAD), "{expected:?}: {made:?}");
        if *class != ReadBack::NotReadable {
            assert_eq!(*class, ReadBack::Exact(expected), "{service:?}, {waited:?}");
        }
        drop(host);
        scheduler.stop();
    }
    Ok(())
}

/// Fixed (test): the preparations of the test of the place of the thread that opens, so that a
/// watcher opened before that place is given back would be seen.
const OPENINGS: usize = 64;

/// `the_thread_that_opens_gives_its_place_back_before_the_watcher` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` of docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md):
/// one dedicated thread allowed, each preparation opens the device on its thread, then starts
/// the watcher of the device: the watcher always finds the place given back. The window it
/// guards is a few instructions: without the wait for the end, it was not seen failing in three
/// runs; `a_wait_for_the_end_returns_once_the_place_is_given_back` (`t3dd_tasks`) sees the wait
/// itself fail without it.
#[test]
fn the_thread_that_opens_gives_its_place_back_before_the_watcher() -> Outcome {
    let scheduler = scheduler_with(ThreadClass::Standard, ThreadClass::Standard, Some(1))?;
    let commands = commands()?;
    for _ in 0..OPENINGS {
        let mut host = host_of(&P_OPENS, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        // Stopped, its watcher closes the device and ends, and gives its place back.
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        drop(host);
        let freed = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            !scheduler
                .thread_list()
                .iter()
                .any(|thread| matches!(thread.kind, t3dd_tasks::ThreadKind::Dedicated(_)))
        });
        if !freed {
            return Err("the watcher never gave its place back".into());
        }
    }
    scheduler.stop();
    Ok(())
}

/// `a_panic_while_the_device_opens_interrupts_the_preparation` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` of docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md): the
/// making of the realization panics on the thread that opens the device; the preparation gives
/// « interrupted », as a panic on its own thread does, and the start fails naming it.
#[test]
fn a_panic_while_the_device_opens_interrupts_the_preparation() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let Err(refused) = host_of(&P_PANICS, &Start::on(Vec::new()), &scheduler, &commands) else {
        return Err("a start whose opening panics succeeded".into());
    };
    let said = refused.to_string();
    assert!(
        said.contains(t3dd_module::codes::PREPARE_INTERRUPTED.as_str()),
        "{said}"
    );
    scheduler.stop();
    Ok(())
}

/// The service of the objects by the module `gpu` running: the lots of service a destruction
/// asks, and those a service point asks for what it left, on a device of the reference backend
/// the test reaches through the state of the module.
mod objects_served {
    use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64};
    use std::sync::Weak;

    use crate::queue::timeline::TimelinePoint;

    use t3dd_base::{Rate, RateAnchor};
    use t3dd_command::{EVENT_PAYLOAD_WORDS, EventPayload};
    use t3dd_ecs::StepTime;
    use t3dd_ecs::change::{NodeSet, VersionRange};
    use t3dd_module::ServiceRequester;
    use t3dd_settings::commands::SettingsService;
    use t3dd_settings::fact_names::GPU_MEMORY_BUDGET_BYTES;
    use t3dd_settings::test_support::{TEST_SAVES_SOURCE, test_settings_service};
    use t3dd_settings::{SettingValue, SettingsBuilder};

    use super::*;
    use crate::backend::objects::GrowthRefusal;
    use crate::binding::{SamplerDesc, ViewDesc, ViewResource};
    use crate::commands::memory::memory_status_of;
    use crate::commands::memory::{
        DescriptionResult, MemoryReport, MemoryStatusResult, PRESSURE_CHANGED, QueueListResult,
        ResourceEntryResult, ResourceListResult, TRIMMED,
    };
    use crate::commands::status::{NoDevice, encode_status_of};
    use crate::memory::heap::TrimReport;
    use crate::memory::kinds::{
        DeviceObject, MemoryKind, Placement, TextureDesc, TextureFormat, TextureUsage,
    };
    use crate::model::handles::BufferId;
    use crate::module_device;
    use crate::queue::QueueRole;
    use crate::reference::CaseContent;
    use crate::retire::tests::{
        CreationStop, DEVICE_ENDED, EndLog, RING_CHANGES, RING_NOT_MADE, SYSTEM_ENDED,
        budget_read_from, buffer_desc, ends_noted_in, fill_the_retire_queue, heap_desc, own_bytes,
        reference, ring_changes_refused_by, stopped_at, view_of,
    };
    use crate::settings::memory::{OBJECTS_LOWEST, RETIRE_CAPACITY_LOWEST};

    /// The module `gpu` running, installed in its world, the registry of its commands, and what
    /// its test reaches through its state: its device and what asks its service. The device is
    /// declared first, so that a test that fails still lets it go before the module drops it,
    /// then its system.
    struct ServingHost {
        device: Arc<GpuDevice>,
        requester: ServiceRequester,
        host: ModuleHost,
        registry: Arc<Registry>,
        settings: SettingsService,
        world: World,
        scheduler: Scheduler,
    }

    impl ServingHost {
        /// The module `gpu` of `present` running, the facts of its opening taken.
        fn start(present: &'static PresentModule) -> Outcome<Self> {
            Self::start_with(present, Vec::new())
        }

        /// The module `gpu` of `present` running with `settings`, the facts of its opening
        /// taken.
        fn start_with(
            present: &'static PresentModule,
            settings: Vec<Box<dyn SettingSetValue>>,
        ) -> Outcome<Self> {
            let scheduler = scheduler()?;
            let (mut host, registry) =
                host_with_commands(present, &Start::on(settings), &scheduler, Capabilities::GPU)?;
            let mut world = new_world(&host)?;
            installed(&mut host, &mut world)?;
            facts_of(&host);
            let device = device_of(&world)?;
            let requester = requester_of(&world)?;
            Ok(Self {
                device,
                requester,
                host,
                registry,
                settings: gpu_settings()?,
                world,
                scheduler,
            })
        }

        /// The gate of the commands of its registry.
        fn gate(&self) -> Outcome<CommandGate> {
            Ok(CommandGate::open(&self.registry)?)
        }

        /// Writes `value` to the setting `name` from the session, through the registry of the
        /// settings, then gives the pass to a lot of service, as node S3 takes it: the sets of
        /// the modules it told.
        fn change(&mut self, name: &str, value: SettingValue) -> Outcome<u32> {
            t3dd_settings::test_support::write_in_session(
                &mut self.settings,
                &self.registry,
                name,
                value,
            )?;
            let mut ctx = ServiceContext::main(&mut self.world);
            let report = serve_point_lending(&mut self.host, &mut ctx, Some(&mut self.settings));
            Ok(report.settings_told)
        }

        /// A lot of service of the main track: the modules served in it.
        fn lot(&mut self) -> u32 {
            let mut ctx = ServiceContext::main(&mut self.world);
            serve_point(&mut self.host, &mut ctx).served
        }

        /// Whether a lot of service is asked.
        fn asked(&self) -> bool {
            self.host.board().pending()
        }

        /// Stops the module, then the scheduler; its device let go first.
        fn stop(self) {
            let Self {
                scheduler,
                mut host,
                mut world,
                device,
                ..
            } = self;
            drop(device);
            let mut ctx = ServiceContext::main(&mut world);
            host.stop_all(&mut ctx, ChangeCause::HostStop);
            scheduler.stop();
        }
    }

    /// The settings service of a game, its registry holding the sets and the keys the module
    /// declares, frozen.
    fn gpu_settings() -> Outcome<SettingsService> {
        let declared = OPENS.declare()?;
        let mut builder =
            SettingsBuilder::new(NO_MODULES, HostKind::Game, HostProfile::Development);
        for keyed in declared.keyed_sets() {
            builder.declare_keys(keyed.name, &keyed.keys);
        }
        for set in declared.setting_sets() {
            builder.add_set(crate::MODULE_NAME, set)?;
        }
        let (registry, _) = builder.freeze()?;
        Ok(test_settings_service(registry, TEST_SAVES_SOURCE))
    }

    /// Gives lots of service while one is asked, at most `most`: the lots given.
    fn lots_asked(running: &mut ServingHost, most: u32) -> u32 {
        let mut given = 0;
        while running.asked() && given < most {
            let _ = running.lot();
            given += 1;
        }
        given
    }

    /// A display of another rate read while the module runs, through the registry of the
    /// settings: `gpu.timing.history_images` follows its rule and runs at once (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
    /// line 3); the module carries it and asks its own service point, which resizes the history
    /// of the ranges to `gpu.timing.history_ms` back at the new rate, with nothing else to do.
    /// Faults seen failing: the value held waiting for a reload of the surfaces no one says, and,
    /// the value carried, no service point asked, the history kept at its size of the opening.
    #[test]
    fn a_display_of_another_rate_resizes_the_history_of_the_times() -> Outcome {
        use t3dd_settings::SettingsEntry;
        use t3dd_settings::fact_names::DISPLAY_MAX_REFRESH_HZ;
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let _ = lots_asked(&mut running, 8);
        // Opened without a display read: 2 000 images of 32 ranges.
        assert_eq!(device.timing.history_images(), 2_000);
        assert_eq!(device.timing.history_places(), 64_000);
        // A display of 240 Hz: two seconds are 480 images.
        let facts = FactSet::new().with(DISPLAY_MAX_REFRESH_HZ, FactValue::Float(240.0));
        let _ = running.settings.apply(1, SettingsEntry::Facts(facts));
        running.settings.close_pass(&running.registry);
        let mut ctx = ServiceContext::main(&mut running.world);
        let report = serve_point_lending(&mut running.host, &mut ctx, Some(&mut running.settings));
        assert_eq!(
            (report.settings_told, report.waits_told),
            (1, 0),
            "{report:?}"
        );
        assert_eq!(device.timing.history_images(), 480);
        // The engine at rest: only the service point the change asked resizes the history.
        assert!(lots_asked(&mut running, 8) >= 1, "a service point asked");
        assert_eq!(device.timing.history_places(), 480 * 32);
        assert_eq!(device.timing.images_held(), 480);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// `gpu.timing.range_history_bytes` lowered while the module runs, the engine at rest: the
    /// service point the change asks cuts the history, and `gpu.status` says it at once. Fault
    /// seen failing: the cut set only at a service point something else asks.
    #[test]
    fn a_lower_ceiling_of_the_history_is_said_at_once() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let _ = lots_asked(&mut running, 8);
        let told = running.change(
            GpuTimingSettings::RANGE_HISTORY_BYTES_NAME,
            SettingValue::Unsigned(65_536),
        )?;
        assert_eq!(told, 1);
        assert!(lots_asked(&mut running, 8) >= 1, "a service point asked");
        let counts = device.timing_counts();
        assert_eq!(counts.history_places, 65_536 / 56);
        assert_eq!((counts.history_capped, counts.history_cuts), (true, 1));
        // The same value again asks nothing.
        let _ = running.change(
            GpuTimingSettings::RANGE_HISTORY_BYTES_NAME,
            SettingValue::Unsigned(65_536),
        )?;
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// The times of presentation `surface` of `device` keeps once `frames` images, numbered
    /// from `first`, are presented from `target`: at most the size of its history.
    fn times_kept(
        surface: &mut crate::GpuSurface,
        device: &GpuDevice,
        first: u64,
        frames: u64,
        target: crate::TextureId,
    ) -> usize {
        use crate::surface::tests::{acquired, presented};
        for frame in first..first + frames {
            let image = acquired(surface, device);
            let _ = presented(surface, device, frame, target, image);
        }
        let _ = surface.link_update();
        surface.presented_times().len()
    }

    /// `gpu.timing.history_images` changed through the registry of the settings while the
    /// module runs, on the reference device: a surface made before keeps the size of its
    /// history of the times of presentation, after a `recreate` too; a surface made after takes
    /// the new one (§9; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` lines 12 and 17). Fault seen failing: a value that waits
    /// for a reload no one says, so that the surface made after kept the size before.
    #[test]
    fn a_surface_keeps_the_size_of_its_history_and_a_new_one_takes_the_new() -> Outcome {
        use crate::SurfaceTarget;
        use crate::commands::read::tests::texture_sent;
        use crate::surface::tests::{SIDE, desc};
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let images = GpuTimingSettings::HISTORY_IMAGES_NAME;
        let _ = running.change(images, SettingValue::Unsigned(8))?;
        let _ = lots_asked(&mut running, 8);
        // The output presented: a texture of the size of the surfaces, sent through a lease of
        // the background regions the service points of the installation opened.
        let texels = vec![1_u8; crate::retire::widen(SIDE * SIDE * 4)];
        let mut leased = device.begin_background_region()?;
        let target = texture_sent(
            &device,
            &mut leased,
            [SIDE, SIDE],
            TextureUsage::COPY_SOURCE,
            &texels,
        );
        drop(leased);
        let mut before = device.create_surface(SurfaceTarget::Offscreen, &desc())?;
        assert_eq!(times_kept(&mut before, &device, 0, 20, target), 8);
        let _ = running.change(images, SettingValue::Unsigned(16))?;
        let _ = lots_asked(&mut running, 8);
        assert_eq!(device.timing.history_images(), 16, "runs at once");
        // Made before: its size, also once made again.
        before.recreate(&device, [SIDE; 2])?;
        assert_eq!(times_kept(&mut before, &device, 20, 20, target), 8);
        // Made after: the new size.
        let mut after = device.create_surface(SurfaceTarget::Offscreen, &desc())?;
        assert_eq!(times_kept(&mut after, &device, 40, 20, target), 16);
        drop((before, after));
        drop(device);
        running.stop();
        Ok(())
    }

    /// The buffers, the views and the samplers `device` holds.
    fn held(device: &GpuDevice) -> (u32, u32, u32) {
        let objects = &device.objects;
        (
            objects.buffers.held_count(),
            objects.views.held_count(),
            objects.samplers.held_count(),
        )
    }

    #[test]
    fn a_destroyed_object_is_given_back_by_the_running_module() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let before = held(&device);
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        assert!(!running.asked());
        device.destroy(DeviceObject::Buffer(buffer))?;
        // The destruction asks a lot of service; the module gives the buffer back in it.
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        assert_eq!(held(&device), before);
        // Nothing left: nothing asked.
        assert!(!running.asked());
        assert_eq!(running.lot(), 0);
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_resource_freed_of_its_views_leaves_without_a_new_destroy() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let before = held(&device);
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        let view = view_of(&device, ViewResource::Buffer(buffer));
        device.destroy(DeviceObject::Buffer(buffer))?;
        device.destroy(DeviceObject::View(view))?;
        // The lot the destructions asked: the buffer waits on its view, whose case is nulled;
        // that asks the next lot.
        assert_eq!(running.lot(), 1);
        assert_eq!(
            reference(&device).resource_case(view.index()),
            Some(CaseContent::NeutralBuffer)
        );
        assert!(running.asked());
        // The view released puts the buffer back, which asks the next lot.
        assert_eq!(running.lot(), 1);
        assert_eq!(held(&device).1, before.1);
        assert!(device.resource(DeviceObject::Buffer(buffer)).is_some());
        assert!(running.asked());
        // The buffer released: nothing left, nothing asked.
        assert_eq!(running.lot(), 1);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        assert_eq!(held(&device), before);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_view_or_a_sampler_destroyed_alone_is_given_back_by_the_running_module() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        let before = held(&device);
        let view = view_of(&device, ViewResource::Buffer(buffer));
        let sampler = device.create_sampler(&SamplerDesc::default())?;
        let realization = reference(&device);
        device.destroy(DeviceObject::View(view))?;
        // The lot the destruction asked nulls the case of the view, and asks the next one,
        // which gives the view back: its case free in its table, nothing more asked.
        assert_eq!(running.lot(), 1);
        assert_eq!(
            realization.resource_case(view.index()),
            Some(CaseContent::NeutralBuffer)
        );
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(held(&device).1, before.1);
        assert!(!running.asked());
        // A sampler two owners hold: the first to leave gives nothing back and asks nothing.
        assert_eq!(device.create_sampler(&SamplerDesc::default())?, sampler);
        device.destroy(DeviceObject::Sampler(sampler))?;
        assert!(!running.asked());
        // Its last use, the same as a view.
        device.destroy(DeviceObject::Sampler(sampler))?;
        assert_eq!(running.lot(), 1);
        assert_eq!(
            realization.sampler_case(sampler.index()),
            Some(CaseContent::NeutralTexture)
        );
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(held(&device), before);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_wait_on_the_card_asks_no_service() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let before = held(&device);
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        let named = device.create_buffer(&buffer_desc(256), None)?;
        let view = view_of(&device, ViewResource::Buffer(named));
        let realization = reference(&device);
        let main = device.queues().native(QueueRole::Main);
        let submitted = realization.simulate_submission(main);
        // The view first, so that the lot tries it before the buffer holds the head.
        device.destroy(DeviceObject::View(view))?;
        device.destroy(DeviceObject::Buffer(buffer))?;
        // The card has not reached what both wait for: the lot their destructions asked
        // refuses to null the case of the view and to release the buffer, and asks nothing
        // more.
        assert_eq!(running.lot(), 1);
        assert!(!running.asked());
        assert_eq!(running.lot(), 0);
        assert!(device.resource(DeviceObject::Buffer(buffer)).is_some());
        assert!(matches!(
            realization.resource_case(view.index()),
            Some(CaseContent::Object { .. })
        ));
        // The card reaches it, and what sees it asks the service: the buffer leaves and the
        // case is nulled, which asks the lot that gives the view back.
        realization.simulate_progress(main, submitted);
        running.requester.request();
        assert_eq!(running.lot(), 1);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(held(&device).1, before.1);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// Where the next creation of a view of the devices of `view_stops` stops.
    static VIEW_STOP: CreationStop = CreationStop::new();

    /// A card whose creations stop at `VIEW_STOP` once a test arms it.
    fn view_stops(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(stopped_at(&VIEW_STOP)))
    }

    static REFUSED_VIEW: GpuModule = GpuModule::new(&[realization(view_stops)], None);
    static P_REFUSED_VIEW: PresentModule = present(&REFUSED_VIEW);

    /// What a creation stopped at `stop`, made by `create` on another thread, saw on the
    /// thread of the test: `between` runs once the dependant is taken, before the creation is
    /// let go to be refused; then the creation's result. Nothing is asserted before the second
    /// meeting, so that a failure never leaves the other thread waiting; a creation that ends
    /// without the stop, or a `between` that panics, still makes the meetings it owes.
    fn refused_meanwhile<T: Send, S>(
        stop: &CreationStop,
        create: impl FnOnce() -> Result<T, GpuError> + Send,
        between: impl FnOnce() -> S,
    ) -> Outcome<(S, Result<T, GpuError>)> {
        std::thread::scope(|scope| {
            let making = scope.spawn(|| {
                let _owed = stop.creating();
                create()
            });
            stop.meet();
            let seen = {
                let _owed = stop.between();
                between()
            };
            let made = making.join().map_err(|_| "the creation stopped panicked")?;
            Ok((seen, made))
        })
    }

    #[test]
    fn a_view_refused_while_its_resource_retires_gives_the_resource_back() -> Outcome {
        let mut running = ServingHost::start(&P_REFUSED_VIEW)?;
        let device = Arc::clone(&running.device);
        let before = (held(&device), device.memory_status().taken_bytes);
        let buffer = device.create_buffer(&buffer_desc(own_bytes(&device)), None)?;
        VIEW_STOP.arm();
        let view = ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: false,
        };
        // The view has taken its dependant on the buffer: the buffer destroyed, the lot its
        // destruction asked parks it, and asks nothing more.
        let ((destroyed, served, parked, asked), made) = refused_meanwhile(
            &VIEW_STOP,
            || device.create_view(&view),
            || {
                let destroyed = device.destroy(DeviceObject::Buffer(buffer));
                let served = running.lot();
                (
                    destroyed,
                    served,
                    device.waiting_on_views(),
                    running.asked(),
                )
            },
        )?;
        assert_eq!(destroyed, Ok(()));
        assert_eq!((served, parked, asked), (1, 1, false));
        // The view refused gives the buffer back aside, which asks the lot that releases it.
        assert!(matches!(made, Err(GpuError::NativeRefused { .. })));
        assert_eq!(device.waiting_on_views(), 0);
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        assert_eq!((held(&device), device.memory_status().taken_bytes), before);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// Where the next creation of a placed resource of the devices of `placement_stops` stops.
    static PLACEMENT_STOP: CreationStop = CreationStop::new();

    /// A card whose creations stop at `PLACEMENT_STOP` once a test arms it.
    fn placement_stops(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(stopped_at(&PLACEMENT_STOP)))
    }

    static REFUSED_PLACEMENT: GpuModule = GpuModule::new(&[realization(placement_stops)], None);
    static P_REFUSED_PLACEMENT: PresentModule = present(&REFUSED_PLACEMENT);

    /// Fixed (test): the bytes of the heap of the test, which holds its placed buffer.
    const HEAP_BYTES: u64 = 1 << 20;

    #[test]
    fn a_placement_refused_while_its_heap_retires_gives_the_heap_back() -> Outcome {
        let mut running = ServingHost::start(&P_REFUSED_PLACEMENT)?;
        let device = Arc::clone(&running.device);
        let before = (held(&device), device.memory_status().taken_bytes);
        let heap = device.create_heap(&heap_desc(HEAP_BYTES))?;
        PLACEMENT_STOP.arm();
        let desc = buffer_desc(256);
        // The placement has taken its dependant on the heap: the heap destroyed, the lot its
        // destruction asked parks it, and asks nothing more.
        let ((destroyed, served, kept, asked), made) = refused_meanwhile(
            &PLACEMENT_STOP,
            || device.create_buffer(&desc, Some(Placement { heap, offset: 0 })),
            || {
                let destroyed = device.destroy(DeviceObject::Heap(heap));
                let served = running.lot();
                let kept = device.resource(DeviceObject::Heap(heap)).is_some();
                (destroyed, served, kept, running.asked())
            },
        )?;
        assert_eq!(destroyed, Ok(()));
        assert_eq!((served, kept, asked), (1, true, false));
        // The placement refused gives the heap back aside, which asks the lot that releases it.
        assert!(matches!(made, Err(GpuError::NativeRefused { .. })));
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(device.resource(DeviceObject::Heap(heap)), None);
        assert_eq!((held(&device), device.memory_status().taken_bytes), before);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// Fixed (test): the step the reference rounds its heaps to, for the tests of their bytes.
    const HEAP_STEP: u64 = 4_096;

    #[test]
    fn a_heap_counts_the_bytes_its_realization_made() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        reference(&device).make_heaps(HEAP_STEP, 0);
        let taken = || memory_status_of(&device, None).taken_bytes;
        let before = taken();
        // A heap of one byte: its footprint is the step, and the budget takes what was made.
        let heap = device.create_heap(&heap_desc(1))?;
        assert_eq!(taken(), before + HEAP_STEP);
        let entry = device.resource(DeviceObject::Heap(heap));
        assert_eq!(
            entry.map(|entry| (entry.bytes, entry.taken_bytes)),
            Some((1, Some(HEAP_STEP))),
            "the bytes asked, and those made"
        );
        assert_eq!(memory_status_of(&device, None).heaps_past_footprint, 0);
        // Released, it gives back what it took.
        assert_eq!(device.destroy(DeviceObject::Heap(heap)), Ok(()));
        running.lot();
        assert_eq!(device.resource(DeviceObject::Heap(heap)), None);
        assert_eq!(taken(), before);
        drop(device);
        running.stop();
        Ok(())
    }

    /// Fixed (format): what the journal says of a heap made past its footprint; written by the
    /// test that sets the reference to do so, alone.
    const HEAP_PAST_SAID: &str = "the API made a heap of other bytes than its footprint";

    #[test]
    fn a_heap_made_past_its_footprint_is_said() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        reference(&device).make_heaps(HEAP_STEP, HEAP_STEP);
        let before = (
            memory_status_of(&device, None).taken_bytes,
            t3dd_journal::newest_sequence(),
        );
        let heap = device.create_heap(&heap_desc(1))?;
        let status = memory_status_of(&device, None);
        assert_eq!(status.heaps_past_footprint, 1);
        assert_eq!(
            status.taken_bytes,
            before.0 + 2 * HEAP_STEP,
            "the bytes made"
        );
        assert_eq!(
            journal_lines_after(before.1, GPU_CHANNEL, HEAP_PAST_SAID)?,
            1
        );
        assert_eq!(device.destroy(DeviceObject::Heap(heap)), Ok(()));
        running.lot();
        assert_eq!(memory_status_of(&device, None).taken_bytes, before.0);
        drop(device);
        running.stop();
        Ok(())
    }

    /// Fixed (format): what the journal says of the growth the test of a refused growth sets
    /// the reference to refuse; written by it alone.
    const GROWTH_REFUSED_SAID: &str =
        "the reserves of image of 3 parts were refused at the service point (gpu.table_full)";

    #[test]
    fn a_refused_growth_of_the_image_cases_is_said_once() -> Outcome {
        let running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let refused = || encode_status_of(&device).image_case_growth_refused;
        assert_eq!(refused(), 0);
        reference(&device).refuse_growth_once(GrowthRefusal {
            wanted: 3,
            error: GpuError::TableFull {
                table: "buffers",
                capacity: 1,
                setting: crate::GpuHandleSettings::MAX_BUFFERS_NAME,
            },
        });
        let before = t3dd_journal::newest_sequence();
        let _ = device.serve_objects();
        assert_eq!(refused(), 1);
        assert_eq!(
            journal_lines_after(before, GPU_CHANNEL, GROWTH_REFUSED_SAID)?,
            1
        );
        // The next service point, without a refusal, says nothing more.
        let before = t3dd_journal::newest_sequence();
        let _ = device.serve_objects();
        assert_eq!(refused(), 1);
        assert_eq!(
            journal_lines_after(before, GPU_CHANNEL, GROWTH_REFUSED_SAID)?,
            0
        );
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_block_refused_at_its_first_range_asks_the_service() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let heaps = || device.objects.heaps.held_count();
        let before = (heaps(), device.memory_status().taken_bytes);
        // The block made for the buffer refuses its first range: the buffer is refused, and the
        // block, empty, enters the queue of retirements.
        let blocks = &device.objects.blocks;
        blocks.refuse_new_take.store(true, Ordering::Relaxed);
        let refused = device.create_buffer(&buffer_desc(256), None);
        blocks.refuse_new_take.store(false, Ordering::Relaxed);
        assert!(refused.is_err());
        assert_eq!(heaps(), before.0 + 1);
        // It asks the lot that gives the block back.
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!((heaps(), device.memory_status().taken_bytes), before);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// The budget the devices of `budget_moves` read: the simulated one until a test moves it.
    static MOVED_BUDGET: AtomicU64 = AtomicU64::new(SIMULATED_BUDGET_BYTES);

    /// A card whose budget a test moves from outside the device.
    fn budget_moves(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(budget_read_from(&MOVED_BUDGET)))
    }

    static MOVES: GpuModule = GpuModule::new(&[realization(budget_moves)], None);
    static P_MOVES: PresentModule = present(&MOVES);

    #[test]
    fn a_budget_read_changed_is_published_as_a_fact() -> Outcome {
        let mut running = ServingHost::start(&P_MOVES)?;
        // The budget the system gives moves: the next lot of service of the module reads it
        // and publishes it.
        let budget = SIMULATED_BUDGET_BYTES / 2;
        MOVED_BUDGET.store(budget, Ordering::Relaxed);
        running.requester.request();
        assert_eq!(running.lot(), 1);
        let published = facts_of(&running.host);
        assert_eq!(
            published.get(GPU_MEMORY_BUDGET_BYTES),
            &FactValue::Unsigned(budget)
        );
        // The budget unchanged: a lot of service publishes nothing.
        running.requester.request();
        assert_eq!(running.lot(), 1);
        assert_eq!(facts_of(&running.host).len(), 0);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_destruction_and_the_service_it_asks_allocate_nothing() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let round = |running: &mut ServingHost| -> Outcome<(BufferId, u64)> {
            let buffer = device.create_buffer(&buffer_desc(256), None)?;
            let view = view_of(&device, ViewResource::Buffer(buffer));
            let mut refused = 0;
            let counted = allocations_of!(|| {
                for object in [DeviceObject::Buffer(buffer), DeviceObject::View(view)] {
                    refused += usize::from(device.destroy(object).is_err());
                }
                // The neutral value, the view (which gives back the buffer parked on it, and
                // asks), the buffer: each service point asks the next.
                for _ in 0..3 {
                    device.serve_objects();
                }
            });
            assert_eq!(refused, 0);
            assert!(running.asked());
            running.lot();
            Ok((buffer, counted))
        };
        // Warm, then once more: the destructions and the service points they ask allocate
        // nothing on their thread.
        round(&mut running)?;
        let (buffer, allocated) = round(&mut running)?;
        assert_eq!(allocated, 0);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        drop(device);
        running.stop();
        Ok(())
    }

    /// What the ends of the devices of `ends_noted` and of their systems say.
    static ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends in `ENDS`.
    fn ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&ENDS)))
    }

    static ENDING: GpuModule = GpuModule::new(&[realization(ends_noted)], None);
    static P_ENDING: PresentModule = present(&ENDING);

    /// What the ends of the devices of `watched_ends_noted` and of their systems say.
    static WATCHED_ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends, and the threads they end on, in
    /// `WATCHED_ENDS`.
    fn watched_ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&WATCHED_ENDS)))
    }

    static WATCHED_ENDING: GpuModule = GpuModule::new(&[realization(watched_ends_noted)], None);
    static P_WATCHED_ENDING: PresentModule = present(&WATCHED_ENDING);

    #[test]
    fn device_parts_are_dropped_before_the_backend() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let mut host = host_of(
            &P_WATCHED_ENDING,
            &Start::on(Vec::new()),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        // The watcher of the device holds its share of the realization until it ends: the
        // realization ends after the device, on the thread that drops it, the watcher's, then
        // the system.
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        let ends = ends_in_time(&WATCHED_ENDS, 2);
        let on = ends.first().map(|(_, thread)| *thread);
        let on = on.ok_or("the device ended")?;
        assert_eq!(ends, [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)]);
        scheduler.stop();
        Ok(())
    }

    /// The ends `log` notes, `count` of them, read until the closing wait of a device of the
    /// default settings passed: what a watcher that closes a device notes after the stop.
    fn ends_in_time(log: &EndLog, count: usize) -> Vec<(&'static str, std::thread::ThreadId)> {
        let wait = WatchOptions::default()
            .close_wait_ms()
            .map_or(Duration::ZERO, |ms| Duration::from_millis(u64::from(ms)));
        ends_by(log, count, Instant::now() + wait)
    }

    /// The ends `log` notes, `count` of them, read until `deadline`.
    fn ends_by(
        log: &EndLog,
        count: usize,
        deadline: Instant,
    ) -> Vec<(&'static str, std::thread::ThreadId)> {
        let mut ends = Vec::new();
        let _all = t3dd_base::test_support::until_within(
            deadline.saturating_duration_since(Instant::now()),
            TEST_PAUSE,
            &mut || {
                ends.extend(log.taken_with_threads());
                ends.len() >= count
            },
        );
        ends
    }

    /// Whether the device `weak` names is held by at most `holders` strong references before the
    /// closing wait of a device of the default settings passed, read without ever holding it: 0
    /// for a device closed.
    fn held_in_time(weak: &Weak<GpuDevice>, holders: usize) -> bool {
        let wait = WatchOptions::default()
            .close_wait_ms()
            .map_or(Duration::ZERO, |ms| Duration::from_millis(u64::from(ms)));
        t3dd_base::test_support::until_within(wait, TEST_PAUSE, &mut || {
            weak.strong_count() <= holders
        })
    }

    /// What the ends of the devices of `closed_ends_noted` and of their systems say.
    static CLOSED_ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends in `CLOSED_ENDS`.
    fn closed_ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&CLOSED_ENDS)))
    }

    static CLOSED: GpuModule = GpuModule::new(&[realization(closed_ends_noted)], None);
    static P_CLOSED: PresentModule = present(&CLOSED);

    #[test]
    fn the_watcher_closes_the_device() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let mut host = host_of(&P_CLOSED, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let weak = weak_device(ctx.world)?;
        let close_wait = WatchOptions::default().close_wait_ms()?;
        // The stop gives the device to its watcher, which closes it on its own thread, drops the
        // system after it, and ends, within the closing wait from the stop: ends noted later are
        // not read.
        let stopped = Instant::now();
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        let within = stopped + Duration::from_millis(u64::from(close_wait));
        let ends = ends_by(&CLOSED_ENDS, 2, within);
        let here = std::thread::current().id();
        let on = ends.first().map(|(_, thread)| *thread);
        let on = on.ok_or("the device closed within the closing wait")?;
        assert_ne!(on, here, "not on the node of the stop");
        assert_eq!(ends, [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)]);
        assert!(weak.upgrade().is_none());
        closed_with_work_in_flight(&scheduler, &commands)?;
        scheduler.stop();
        Ok(())
    }

    /// Fixed (test): the deadline of a hang of a device with work in flight, the longest.
    const IN_FLIGHT_HANG_MS: u32 = 60_000;
    /// Fixed (test): the closing wait of that device.
    const IN_FLIGHT_CLOSE_WAIT_MS: u32 = 2_000;
    /// Fixed (test): the pause of its stop between its cut and the letting go of its share of
    /// the realization: a watcher that closed without waiting for it would leave the end of the
    /// realization to the stop.
    const STOP_PAUSE_MS: u64 = 100;

    /// The end of `the_watcher_closes_the_device`: a value in flight the card never reaches, the
    /// deadline of a hang a minute; the stop cuts the wait of the watcher, which closes the device
    /// on its thread within the closing wait, the realization ending there, never on the stop's.
    fn closed_with_work_in_flight(scheduler: &Scheduler, commands: &Arc<Registry>) -> Outcome {
        let watch = GpuWatchSettings {
            hang_ms: IN_FLIGHT_HANG_MS,
            ..GpuWatchSettings::default()
        };
        let closing = GpuDeviceSettings {
            close_wait_ms: IN_FLIGHT_CLOSE_WAIT_MS,
            ..GpuDeviceSettings::default()
        };
        let start = Start::on(vec![Box::new(watch), Box::new(closing)]);
        let mut host = host_of(&P_CLOSED, &start, scheduler, commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let device = device_of(ctx.world)?;
        device.pause_stop_after_cut(STOP_PAUSE_MS);
        let deadline = Instant::now() + Duration::from_millis(u64::from(IN_FLIGHT_CLOSE_WAIT_MS));
        in_flight(&device, deadline)?;
        let weak = Arc::downgrade(&device);
        drop(device);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        let ends = ends_by(&CLOSED_ENDS, 2, deadline);
        let on = ends.first().map(|(_, thread)| *thread);
        let on = on.ok_or("the device closed within the closing wait")?;
        assert_ne!(
            on,
            std::thread::current().id(),
            "not on the node of the stop"
        );
        assert_eq!(ends, [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)]);
        assert!(weak.upgrade().is_none());
        Ok(())
    }

    /// Submits on the main queue of `device`, a device of the reference, a value its card never
    /// reaches, armed on the watcher; returns once the watcher sleeps on it, by `deadline`.
    fn in_flight(device: &GpuDevice, deadline: Instant) -> Outcome {
        let main = device.queues().native(crate::queue::QueueRole::Main);
        let reference: &ReferenceDevice = device
            .realization()
            .downcast_ref()
            .ok_or("a device of the reference")?;
        reference.hold_queue(main, true);
        let mut list = crate::backend::submit::BatchList::with_places(0, 0);
        let value = device.backend_ref().submit(main, &mut list, &[])?;
        device.arm_submitted(main, value);
        // No pause but a yield of the thread between two looks.
        if t3dd_base::test_support::until_within(
            deadline.saturating_duration_since(Instant::now()),
            Duration::ZERO,
            &mut || reference.is_waiting(),
        ) {
            Ok(())
        } else {
            Err("the watcher waits for the value in flight".into())
        }
    }

    #[test]
    fn a_tool_woken_by_a_service_point_finds_the_reservoir_grown() -> Outcome {
        use crate::settings::tape::{CHUNKS_LOWEST, GpuTapeSettings};
        use crate::tape::recorder::{PassHeader, PassRegion};

        let scheduler = scheduler()?;
        let commands = commands()?;
        let tapes = GpuTapeSettings {
            chunks: CHUNKS_LOWEST,
            ..GpuTapeSettings::default()
        };
        let mut host = host_of(
            &P_OPENS,
            &Start::on(vec![Box::new(tapes)]),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let device = device_of(ctx.world)?;
        let header = PassHeader::main(1, PassRegion::without());
        // Every chunk held: a pass is refused, and the next service point grows the reservoir.
        let holders = (0..device.tape_chunks().free)
            .map(|_| device.begin_copy(&header))
            .collect::<Result<Vec<_>, _>>()?;
        let refused = device.begin_copy(&header)?.finish();
        assert!(matches!(refused, Err(GpuError::TapeFull { .. })));
        requester_of(ctx.world)?.request();
        serve_point(&mut host, &mut ctx);
        // The end of the service point, which wakes the tools, comes after the growth.
        assert_eq!(device.grown_at_end_of_service(), 1);
        drop(holders);
        drop(device);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    /// What the ends of the devices of `late_ends_noted` and of their systems say.
    static LATE_ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends in `LATE_ENDS`.
    fn late_ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&LATE_ENDS)))
    }

    static LATE: GpuModule = GpuModule::new(&[realization(late_ends_noted)], None);
    static P_LATE: PresentModule = present(&LATE);

    #[test]
    fn a_device_given_as_its_watcher_ends_is_still_closed() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let watch = GpuWatchSettings {
            hang_ms: IN_FLIGHT_HANG_MS,
            ..GpuWatchSettings::default()
        };
        let mut host = host_of(
            &P_LATE,
            &Start::on(vec![Box::new(watch)]),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let device = device_of(ctx.world)?;
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        in_flight(&device, deadline)?;
        // The watcher ends before the stop: cut, it stops between its first look at the share
        // the stop gives, which finds none, and `done`.
        let hold = device.hold_watcher_before_done();
        device.backend_ref().cut_wait();
        // No pause but a yield of the thread between two looks.
        if !t3dd_base::test_support::until_within(
            deadline.saturating_duration_since(Instant::now()),
            Duration::ZERO,
            &mut || hold.held(),
        ) {
            return Err("the watcher ends".into());
        }
        let weak = Arc::downgrade(&device);
        drop(device);
        // The stop gives the device to the watcher, still serving, and reads `done` not written
        // yet: it leaves the device to it.
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        drop(hold);
        let ends = ends_in_time(&LATE_ENDS, 2);
        let on = ends.first().map(|(_, thread)| *thread);
        let on = on.ok_or("the device closed once the watcher wrote its end")?;
        assert_ne!(
            on,
            std::thread::current().id(),
            "not on the node of the stop"
        );
        assert_eq!(ends, [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)]);
        assert!(weak.upgrade().is_none());
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_drop_of_the_watch_cuts_its_wait() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let watch = GpuWatchSettings {
            hang_ms: IN_FLIGHT_HANG_MS,
            ..GpuWatchSettings::default()
        };
        let mut host = host_of(
            &P_OPENS,
            &Start::on(vec![Box::new(watch)]),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        installed(&mut host, &mut world)?;
        let within = Duration::from_millis(u64::from(IN_FLIGHT_CLOSE_WAIT_MS));
        let device = device_of(&world)?;
        in_flight(&device, Instant::now() + within)?;
        let weak = Arc::downgrade(&device);
        drop(device);
        // The host dropped without a stop: the device goes to its watcher (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
        // line 3 (d)), whose wait the drop cuts; the drop never waits, and the device closes on
        // the watcher well before the deadline of the hang.
        let dropped = Instant::now();
        drop(host);
        assert!(dropped.elapsed() < within, "{:?}", dropped.elapsed());
        assert!(held_in_time(&weak, 0), "the device closed by its watcher");
        assert!(dropped.elapsed() < within, "{:?}", dropped.elapsed());
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_watch_thread_takes_its_class() -> Outcome {
        use t3dd_tasks::DedicatedClass;
        use t3dd_topology::ThreadClass;

        let scheduler = scheduler()?;
        let commands = commands()?;
        // A class no role of service takes by default.
        let watch = GpuWatchSettings {
            thread_class: DedicatedClass::Critical,
            ..GpuWatchSettings::default()
        };
        let start = Start::on(vec![Box::new(watch)]);
        let mut host = host_of(&P_OPENS, &start, &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let watcher = scheduler
            .thread_list()
            .into_iter()
            .find(|thread| thread.name.starts_with("t3dd-gpu-watch"))
            .ok_or("the watcher is a thread of the scheduler")?;
        assert_eq!(watcher.requested, ThreadClass::Critical);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    /// Whether a lot of service is asked before `TEST_WAIT_LIMIT` passes.
    fn asked_in_time(running: &ServingHost) -> bool {
        t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || running.asked())
    }

    #[test]
    fn a_retire_waiting_on_the_card_is_served_once_reached() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        let realization = reference(&device);
        let main = device.queues().native(QueueRole::Main);
        let submitted = realization.simulate_submission(main);
        // Submitted as an image submits: the watcher watches the value.
        device.arm_submitted(main, submitted);
        device.destroy(DeviceObject::Buffer(buffer))?;
        // The lot the destruction asked finds the buffer waiting for the card: it asks nothing
        // more, and arms the value on the watcher.
        assert_eq!(running.lot(), 1);
        assert!(!running.asked());
        assert!(device.resource(DeviceObject::Buffer(buffer)).is_some());
        // The card reaches it: the watcher asks the service, and nobody else does.
        realization.simulate_progress(main, submitted);
        assert!(asked_in_time(&running));
        assert_eq!(running.lot(), 1);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn an_armed_wake_comes_once_its_point_is_reached() -> Outcome {
        // Fixed (test): the window in which a wake armed on a point not reached must not come:
        // long enough for a wrong wake to land, short enough not to slow the test.
        const UNREACHED_QUIET: Duration = Duration::from_millis(10);
        let running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let realization = reference(&device);
        let main = device.queues().native(QueueRole::Main);
        let value = realization.simulate_submission(main);
        device.arm_submitted(main, value);
        let woken = Arc::new(AtomicBool::new(false));
        let (handle_out, handle_in) = std::sync::mpsc::channel();
        let sleeper = {
            let woken = Arc::clone(&woken);
            std::thread::spawn(move || {
                let sent = handle_out.send(t3dd_frame::conductor::WakeHandle::of_current_thread());
                std::thread::park();
                woken.store(sent.is_ok(), Ordering::SeqCst);
            })
        };
        let handle = handle_in.recv()?;
        let point = TimelinePoint {
            role: QueueRole::Main,
            value,
        };
        assert!(!device.reached(point));
        device.arm_wake(point, &handle);
        // Not reached: nobody wakes the thread.
        std::thread::sleep(UNREACHED_QUIET);
        assert!(!woken.load(Ordering::SeqCst));
        // Reached: the watcher wakes it.
        realization.simulate_progress(main, value);
        assert!(t3dd_base::test_support::until_within(
            TEST_WAIT_LIMIT,
            TEST_PAUSE,
            &mut || woken.load(Ordering::SeqCst)
        ));
        sleeper.join().map_err(|_| "the sleeper ends")?;
        drop(device);
        running.stop();
        Ok(())
    }

    /// What asks the service of the module, as the state in `world` holds it.
    fn requester_of(world: &World) -> Outcome<ServiceRequester> {
        Ok(world
            .resource::<GpuState>()?
            .asked
            .requester
            .clone()
            .ok_or("the state holds what asks the service of the module")?)
    }

    /// The reference the state in `world` holds to the device of the module: a weak one, the
    /// strong one taken to make it dropped at once.
    fn weak_device(world: &World) -> Outcome<Weak<GpuDevice>> {
        Ok(Arc::downgrade(&device_of(world)?))
    }

    /// What the ends `log` notes say, the device of `weak` given to its watcher at an end of its
    /// module (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (d)): both noted on one thread, never the one that
    /// ended the module, and the device closed.
    fn ends_on_the_watcher(log: &EndLog, weak: &Weak<GpuDevice>) -> Vec<&'static str> {
        let ends = ends_in_time(log, 2);
        let here = std::thread::current().id();
        assert!(
            ends.iter().all(|(_, on)| *on != here),
            "the device ends on its watcher, never on the thread that ended its module"
        );
        assert!(
            ends.windows(2).all(|pair| pair[0].1 == pair[1].1),
            "the device and its system end on one thread"
        );
        assert!(held_in_time(weak, 0), "the device closed");
        ends.into_iter().map(|(what, _)| what).collect()
    }

    #[test]
    fn the_device_drops_before_its_system_on_every_end() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let ended = [DEVICE_ENDED, SYSTEM_ENDED];
        // The stop: the state taken out of the world, then the module dropped.
        let mut host = host_of(&P_ENDING, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let weak = weak_device(ctx.world)?;
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert_eq!(ends_on_the_watcher(&ENDS, &weak), ended, "at the stop");
        // A panic at the service point: the module dropped, then its state taken out.
        let mut host = host_of(&P_ENDING, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let weak = weak_device(ctx.world)?;
        let requester = requester_of(ctx.world)?;
        ENDS.panic_at_next_service();
        requester.request();
        serve_point(&mut host, &mut ctx);
        assert_eq!(ends_on_the_watcher(&ENDS, &weak), ended, "at the panic");
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        // The host dropped without a stop: the module dropped, its state left in the world.
        let mut host = host_of(&P_ENDING, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        installed(&mut host, &mut world)?;
        let weak = weak_device(&world)?;
        drop(host);
        assert_eq!(
            ends_on_the_watcher(&ENDS, &weak),
            ended,
            "at the drop of the host"
        );
        assert!(matches!(
            world.resource::<GpuState>()?.device(),
            Err(NoDevice::Closed)
        ));
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn gpu_status_says_what_waits_on_its_views() -> Outcome {
        let scheduler = scheduler()?;
        let (mut host, _registry, mut world, mut gate) = gated_host(
            &P_OPENS,
            &Start::on(Vec::new()),
            &scheduler,
            Capabilities::GPU,
        )?;
        let mut ctx = ServiceContext::main(&mut world);
        let waiting = |gate: &mut CommandGate, world: &mut World| -> Outcome<u32> {
            let said: GpuStatus = gate.result(world, GpuStatusCommand::NAME, "{}")?;
            Ok(said.retire.waiting_on_views)
        };
        let device = device_of(ctx.world)?;
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        let view = view_of(&device, ViewResource::Buffer(buffer));
        // The buffer destroyed: the lot of service parks it on its view.
        device.destroy(DeviceObject::Buffer(buffer))?;
        serve_point(&mut host, &mut ctx);
        assert_eq!(waiting(&mut gate, ctx.world)?, 1);
        // The view destroyed and its three lots served (its neutral value, the view, the
        // buffer): nothing waits.
        device.destroy(DeviceObject::View(view))?;
        for _ in 0..3 {
            serve_point(&mut host, &mut ctx);
        }
        assert_eq!(waiting(&mut gate, ctx.world)?, 0);
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        drop(device);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    /// Fixed (format): the command of the trim.
    const TRIM: &str = GpuMemoryTrimCommand::NAME;

    /// A block of the device of `running` emptied: its one buffer given back by a lot of
    /// service. What the memory of the device was then.
    fn block_emptied(running: &mut ServingHost) -> Outcome<MemoryReport> {
        let device = Arc::clone(&running.device);
        let buffer = device.create_buffer(&buffer_desc(256), None)?;
        device.destroy(DeviceObject::Buffer(buffer))?;
        running.lot();
        let report = device.memory_report();
        assert_eq!((report.blocks, report.block_taken_bytes), (1, 0));
        Ok(report)
    }

    /// Fixed (format): the command that says the memory of the device.
    const STATUS: &str = GpuMemoryStatusCommand::NAME;

    /// The blocks open and the heaps held, as `gpu.memory.status` says them through `gate`.
    fn blocks_said(gate: &mut CommandGate, world: &mut World) -> Outcome<(u32, u32)> {
        let said: MemoryStatusResult = gate.result(world, STATUS, "{}")?;
        Ok((said.blocks, said.heaps))
    }

    #[test]
    fn a_trim_answers_what_it_gave_back() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let mut gate = running.gate()?;
        let before = block_emptied(&mut running)?;
        let counted = (before.blocks, before.heaps);
        assert_eq!(blocks_said(&mut gate, &mut running.world)?, counted);
        // The dry run says its bytes and its block, and changes nothing.
        let planned = gate.answer(&mut running.world, CallRequest::json(TRIM, "{}").dry_run())?;
        let plan = planned
            .result_as::<Plan>()
            .ok_or("the dry run answers its plan")?;
        assert!(
            plan.summary.starts_with(&format!(
                "{} bytes in 1 empty blocks",
                before.block_open_bytes
            )),
            "{}",
            plan.summary
        );
        assert_eq!(blocks_said(&mut gate, &mut running.world)?, counted);
        assert!(!running.asked());
        // The call trims, answers what it gave back, and asks the lot that gives it back:
        // after it, the memory counts a block less.
        let trimmed: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(
            trimmed,
            TrimReport {
                given_back_bytes: before.block_open_bytes,
                given_back_blocks: before.blocks,
                refused_blocks: 0,
            }
        );
        assert!(running.asked());
        assert_eq!(running.lot(), 1);
        assert_eq!(
            blocks_said(&mut gate, &mut running.world)?,
            (before.blocks - 1, before.heaps - 1)
        );
        running.stop();
        Ok(())
    }

    #[test]
    fn a_refused_trim_says_its_blocks() -> Outcome {
        let fewest = GpuRetireSettings {
            capacity: RETIRE_CAPACITY_LOWEST,
        };
        let mut running = ServingHost::start_with(&P_OPENS, vec![Box::new(fewest)])?;
        let mut gate = running.gate()?;
        block_emptied(&mut running)?;
        fill_the_retire_queue(&running.device);
        // The queue of retirements full: the block is refused, said, and stays open.
        let trimmed: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(
            trimmed,
            TrimReport {
                given_back_bytes: 0,
                given_back_blocks: 0,
                refused_blocks: 1,
            }
        );
        assert_eq!(running.device.memory_report().blocks, 1);
        running.stop();
        Ok(())
    }

    /// Fixed (test): the most lots of service a change of the upload ring asks, each asking the next: its
    /// buffer made, the ring switched, the views that left emptied, then given back with their
    /// buffer; and one that finds nothing to do.
    const RING_LOTS: u32 = 5;

    /// Grows the upload ring of `running`: an image takes half a region and is refused a whole
    /// one, then the service points it asks grow the ring, and give back the buffer it left. Its size
    /// before.
    fn grow_ring(running: &mut ServingHost) -> Outcome<u64> {
        use crate::backend::objects::RegionOutcome;
        use crate::queue::QueueRole;
        use crate::queue::timeline::TimelinePoint;

        let device = Arc::clone(&running.device);
        let reference = crate::retire::tests::reference(&device);
        let main = device.queues().native(QueueRole::Main);
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        device.take_upload_chunk(0, set / 2, &mut |_| {})?;
        assert!(device.take_upload_chunk(0, set, &mut |_| {}).is_err());
        let value = reference.simulate_submission(main);
        ring.seal(
            0,
            TimelinePoint {
                role: QueueRole::Main,
                value,
            },
        )?;
        reference.simulate_progress(main, value);
        device.objects.ask_service();
        lots_asked(running, RING_LOTS);
        assert!(ring.region_bytes() > set, "the ring grew");
        Ok(set)
    }

    #[test]
    fn a_trim_gives_back_the_grown_ring() -> Outcome {
        use crate::queue::QueueRole;

        let mut running = ServingHost::start(&P_OPENS)?;
        let mut heard = heard_of(&running.registry)?;
        let mut gate = running.gate()?;
        let device = Arc::clone(&running.device);
        let reference = crate::retire::tests::reference(&device);
        let main = device.queues().native(QueueRole::Main);
        let ring = device.upload_ring();
        let taken = device.memory_status().taken_bytes;
        let set = grow_ring(&mut running)?;
        let grown = ring.region_bytes();
        let grown_buffer = ring.native();
        let regions = ring.region_count();
        // A value in flight on the main queue, held at the change: the grown buffer waits for it.
        reference.hold_queue(main, true);
        let value = reference.simulate_submission(main);
        device.arm_submitted(main, value);
        // The trim answers the empty blocks it gave back, none here, and asks the lot that
        // brings the ring back; twice before that lot, the same.
        let trimmed: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(trimmed, TrimReport::default(), "the answer counts no ring");
        let twice: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(twice, TrimReport::default());
        assert!(running.asked());
        trimmed_heard(&mut heard, &running.registry);
        // The lot that makes the buffer asks the one that switches to it.
        lots_asked(&mut running, RING_LOTS);
        assert_eq!(ring.region_bytes(), set, "back to the size of its setting");
        assert_eq!(ring.switched(), 2);
        // The lot that brought it back says its bytes, once.
        assert_eq!(
            trimmed_heard(&mut heard, &running.registry),
            [words(&[(grown - set) * regions, 0, 1])]
        );
        // A lot asked meanwhile gives nothing back while the card holds the buffer, and nothing
        // asks the service before the card moves.
        if running.asked() {
            running.lot();
        }
        assert!(
            reference.read_content(grown_buffer, &mut |_| {}),
            "the grown buffer waits for the card"
        );
        assert!(!running.asked(), "no service point in a loop");
        // The queue let go, and no image: the watcher asks the service point that gives the
        // buffer back, and the budget takes its bytes back.
        reference.hold_queue(main, false);
        reference.simulate_progress(main, value);
        assert!(
            asked_in_time(&running),
            "the buffer that left armed the service"
        );
        lots_asked(&mut running, RING_LOTS);
        assert!(!reference.read_content(grown_buffer, &mut |_| {}));
        assert_eq!(device.memory_status().taken_bytes, taken, "the budget");
        // Nothing left to give back: a second trim answers nothing of the ring.
        let again: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(again, TrimReport::default());
        running.lot();
        // A trim on a card at rest, nothing in flight, no image: the grown buffer leaves at the
        // service point, which asks the next one again, until one gives it back.
        grow_ring(&mut running)?;
        let grown_buffer = ring.native();
        let _: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        for _ in 0..RING_LOTS {
            if !reference.read_content(grown_buffer, &mut |_| {}) {
                break;
            }
            assert!(
                asked_in_time(&running),
                "the service asked again for the buffer that left"
            );
            running.lot();
        }
        assert_eq!(ring.region_bytes(), set, "back to the size of its setting");
        assert!(!reference.read_content(grown_buffer, &mut |_| {}));
        assert_eq!(device.memory_status().taken_bytes, taken, "the budget");
        drop(device);
        running.stop();
        Ok(())
    }

    /// The step of a change of the upload ring the devices of `ring_refusing` refuse.
    static RING_REFUSAL: AtomicU8 = AtomicU8::new(RING_CHANGES);

    /// A card whose changes of the upload ring a test refuses at `RING_REFUSAL`.
    fn ring_refusing(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ring_changes_refused_by(&RING_REFUSAL)))
    }

    static RING_REFUSED: GpuModule = GpuModule::new(&[realization(ring_refusing)], None);
    static P_RING_REFUSED: PresentModule = present(&RING_REFUSED);

    #[test]
    fn a_refused_return_of_the_ring_announces_nothing() -> Outcome {
        let mut running = ServingHost::start(&P_RING_REFUSED)?;
        let mut heard = heard_of(&running.registry)?;
        let mut gate = running.gate()?;
        let device = Arc::clone(&running.device);
        let ring = device.upload_ring();
        let set = grow_ring(&mut running)?;
        let grown = ring.region_bytes();
        let regions = ring.region_count();
        trimmed_heard(&mut heard, &running.registry);
        // Its return refused by the realization: the answer counts no ring, the lot announces
        // nothing, the refusal is counted, and the ring keeps its size.
        RING_REFUSAL.store(RING_NOT_MADE, Ordering::SeqCst);
        let trimmed: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(trimmed, TrimReport::default(), "the answer counts no ring");
        running.lot();
        let refused = trimmed_heard(&mut heard, &running.registry);
        let switch_refused = ring.switch_refused();
        let kept = ring.region_bytes();
        // Allowed again, the return stays asked: the next lots bring it back and say its bytes once.
        RING_REFUSAL.store(RING_CHANGES, Ordering::SeqCst);
        running.requester.request();
        lots_asked(&mut running, RING_LOTS);
        let given = trimmed_heard(&mut heard, &running.registry);
        assert_eq!(refused, Vec::<EventPayload>::new(), "nothing announced");
        assert_eq!((switch_refused, kept), (1, grown));
        assert_eq!(ring.region_bytes(), set, "back to the size of its setting");
        assert_eq!(given, [words(&[(grown - set) * regions, 0, 1])]);
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_trim_of_the_ring_alone_asks_the_service() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let mut gate = running.gate()?;
        let device = Arc::clone(&running.device);
        let ring = device.upload_ring();
        let set = grow_ring(&mut running)?;
        // The buffer the growth left given back by the lot it asked: an engine at rest, nothing
        // asks the service.
        if running.asked() {
            running.lot();
        }
        assert!(!running.asked(), "at rest");
        // No empty block, the ring grown: the answer is 0, and the lot that brings it back is
        // asked all the same.
        let trimmed: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        assert_eq!(trimmed, TrimReport::default());
        let asked = running.asked();
        lots_asked(&mut running, RING_LOTS);
        let size = ring.region_bytes();
        assert!(asked, "a trim of the ring alone asks the service");
        assert_eq!(size, set, "back to the size of its setting");
        drop(device);
        running.stop();
        Ok(())
    }

    /// The five commands of the device, each with arguments it takes.
    const DEVICE_COMMANDS: [(&str, &str); 5] = [
        (TRIM, "{}"),
        (STATUS, "{}"),
        (GpuQueueListCommand::NAME, "{}"),
        (LIST, "{}"),
        (GET, r#"{"handle":"buffer:0v1"}"#),
    ];

    /// What the ends of the devices of `commands_ends_noted` and of their systems say.
    static COMMANDS_ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends in `COMMANDS_ENDS`.
    fn commands_ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&COMMANDS_ENDS)))
    }

    static COMMANDS_ENDING: GpuModule = GpuModule::new(&[realization(commands_ends_noted)], None);
    static P_COMMANDS_ENDING: PresentModule = present(&COMMANDS_ENDING);

    #[test]
    fn the_memory_commands_say_why_they_cannot_answer() -> Outcome {
        let scheduler = scheduler()?;
        // What each of the five commands of the device answers on `host`: its code and the
        // command it advises.
        let refused = |present: &'static PresentModule, start: &Start| -> Outcome<Vec<_>> {
            let (mut host, _registry, mut world, mut gate) =
                gated_host(present, start, &scheduler, Capabilities::NONE)?;
            let mut ctx = ServiceContext::main(&mut world);
            let mut said = Vec::new();
            for (name, args) in DEVICE_COMMANDS {
                let refusal = refusal_of(&*gate.answer(ctx.world, CallRequest::json(name, args))?);
                said.push(refusal.map(|(code, _, hint)| (code, hint)));
            }
            host.stop_all(&mut ctx, ChangeCause::HostStop);
            Ok(said)
        };
        let every = |answer| vec![answer; DEVICE_COMMANDS.len()];
        // Off: no state. The gate says it off, as the host lowered its flag at the launch
        // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 282), and advises to switch it on.
        let off = Start {
            on: false,
            ..Start::on(Vec::new())
        };
        // The kind of host gives no `gpu`: only the module would, once on.
        assert_eq!(
            refused(&P_OPENS, &off)?,
            every(Some((
                t3dd_command::codes::MODULE_OFF,
                Some(ModuleEnableCommand::NAME)
            )))
        );
        // Blocked: no state either, and no `gpu` given while the module does not run; the gate
        // lets its commands reach it, and they say where the verdict of each adapter is.
        let on = Start::on(Vec::new());
        assert_eq!(
            refused(&P_WAITS, &on)?,
            every(Some((t3dd_command::codes::UNAVAILABLE, Some(JOURNAL_READ))))
        );
        // A state without a device: the reason gpu.status says.
        let headless = Start::headless_none();
        let (mut host, _registry, mut world, mut gate) =
            gated_host(&P_OPENS, &headless, &scheduler, Capabilities::GPU)?;
        let mut ctx = ServiceContext::main(&mut world);
        let status: GpuStatus = gate.result(ctx.world, GpuStatusCommand::NAME, "{}")?;
        // Its detail stays the reason of this host, never the device closed.
        assert_eq!(
            (status.state.as_str(), status.detail.as_str()),
            (
                "off",
                "gpu.headless is none: no device in a host without a window"
            )
        );
        let unsupported = Some((
            t3dd_command::codes::UNSUPPORTED_IN_MODE,
            status.detail,
            Some(GpuStatusCommand::NAME),
        ));
        for (name, args) in DEVICE_COMMANDS {
            let without = gate.answer(ctx.world, CallRequest::json(name, args))?;
            assert_eq!(refusal_of(&without), unsupported, "{name}");
        }
        let planned = gate.answer(ctx.world, CallRequest::json(TRIM, "{}").dry_run())?;
        assert_eq!(refusal_of(&planned), unsupported);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        // The host dropped without a stop: the state left in the world reaches a device closed,
        // which its watcher closed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (d)).
        let (mut host, registry) =
            host_with_commands(&P_COMMANDS_ENDING, &on, &scheduler, Capabilities::GPU)?;
        let mut world = new_world(&host)?;
        installed(&mut host, &mut world)?;
        let weak = weak_device(&world)?;
        drop(host);
        assert_eq!(
            ends_on_the_watcher(&COMMANDS_ENDS, &weak),
            [DEVICE_ENDED, SYSTEM_ENDED]
        );
        let mut gate = CommandGate::open(&registry)?;
        let closed_text = String::from("the device of the module gpu is closed");
        for (name, args) in DEVICE_COMMANDS {
            let closed = gate.answer(&mut world, CallRequest::json(name, args))?;
            assert_eq!(
                refusal_of(&closed),
                Some((
                    t3dd_command::codes::UNAVAILABLE,
                    closed_text.clone(),
                    Some(GpuStatusCommand::NAME)
                )),
                "{name}"
            );
        }
        // gpu.status, which the refusals advise, says the device closed in the same words.
        let status: GpuStatus = gate.result(&mut world, GpuStatusCommand::NAME, "{}")?;
        assert_eq!(
            (status.state.as_str(), status.detail.as_str()),
            ("off", closed_text.as_str())
        );
        assert!(status.realization.is_empty() && status.hint_command.is_empty());
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_memory_commands_read_the_device_of_the_module() -> Outcome {
        let scheduler = scheduler()?;
        let (mut host, _registry, mut world, mut gate) = gated_host(
            &P_OPENS,
            &Start::on(Vec::new()),
            &scheduler,
            Capabilities::GPU,
        )?;
        let mut ctx = ServiceContext::main(&mut world);
        // The queues first, before the test reaches the device.
        let queues: QueueListResult = gate.result(ctx.world, GpuQueueListCommand::NAME, "{}")?;
        let roles: Vec<&str> = queues
            .queues
            .iter()
            .map(|queue| queue.role.as_str())
            .collect();
        assert_eq!(roles, QueueRole::ALL.map(QueueRole::as_str));
        let weak = weak_device(ctx.world)?;
        assert!(weak.strong_count() == 1, "after gpu.queue.list");
        // A buffer, a texture and its view, made on the device the state reaches; then the
        // test lets it go: the module alone owns it.
        let owned = buffer_desc(256);
        let shaped = made_texture();
        let (buffer, texture, view) = {
            let device = weak.upgrade().ok_or("the device of the module is open")?;
            let buffer = device.create_buffer(&owned, None)?;
            let texture = device.create_texture(&shaped, None)?;
            let view = view_of(&device, ViewResource::Texture(texture));
            (buffer, texture, view)
        };
        let alone = |weak: &Weak<GpuDevice>| weak.strong_count() == 1;
        assert!(alone(&weak));
        // The memory, without and with groups.
        let said: MemoryStatusResult = gate.result(ctx.world, STATUS, "{}")?;
        assert!(said.buffers >= 1 && said.textures >= 1, "{said:?}");
        assert_eq!(said.groups, None);
        assert!(alone(&weak), "after {STATUS}");
        let account = owned.account.stats().name;
        let said: MemoryStatusResult = gate.result(ctx.world, STATUS, r#"{"by":"account"}"#)?;
        let group = said
            .groups
            .unwrap_or_default()
            .into_iter()
            .find(|group| group.key == account)
            .ok_or("a group of the account of the tests")?;
        assert_eq!(group.bytes, owned.bytes + shaped.packed_bytes());
        assert!(alone(&weak), "after {STATUS} by account");
        // The list: the buffer and the texture of the account.
        let listed: ResourceListResult =
            gate.result(ctx.world, LIST, &format!(r#"{{"account":"{account}"}}"#))?;
        let handles: Vec<&str> = listed
            .resources
            .iter()
            .map(|line| line.handle.as_str())
            .collect();
        assert_eq!(
            handles,
            [
                handle_of("buffer", buffer.raw()),
                handle_of("texture", texture.raw())
            ]
        );
        assert!(alone(&weak), "after {LIST}");
        // The texture, with the case of its view.
        let got: ResourceEntryResult = gate.result(
            ctx.world,
            GET,
            &get_args(&handle_of("texture", texture.raw())),
        )?;
        assert_eq!(got.views, vec![view.raw().index()]);
        assert!(alone(&weak), "after {GET}");
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert!(held_in_time(&weak, 0), "closed by its watcher");
        scheduler.stop();
        Ok(())
    }

    /// The budget the devices of `budget_seen` read.
    static SEEN_BUDGET: AtomicU64 = AtomicU64::new(SIMULATED_BUDGET_BYTES);

    /// A card whose budget a test moves from outside the device.
    fn budget_seen(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(budget_read_from(&SEEN_BUDGET)))
    }

    static SEES: GpuModule = GpuModule::new(&[realization(budget_seen)], None);
    static P_SEES: PresentModule = present(&SEES);

    /// Fixed (test): the share of the budget the memory in use takes in
    /// `a_memory_setting_changed_while_running_is_seen_through_the_module`: half of it, under
    /// the default thresholds, over the lowest bound of the warning.
    const BUDGET_PER_USE: u64 = 2;

    #[test]
    fn a_memory_setting_changed_while_running_is_seen_through_the_module() -> Outcome {
        let mut running = ServingHost::start(&P_SEES)?;
        let mut gate = running.gate()?;
        let pressure = |gate: &mut CommandGate, world: &mut World| -> Outcome<String> {
            let said: MemoryStatusResult = gate.result(world, STATUS, "{}")?;
            Ok(said.pressure)
        };
        // The memory in use at half the budget: normal under the default thresholds.
        let said: MemoryStatusResult = gate.result(&mut running.world, STATUS, "{}")?;
        let used = said.used_bytes.unwrap_or(said.taken_bytes);
        assert!(used > 0, "the device holds memory of its own");
        SEEN_BUDGET.store(used * BUDGET_PER_USE, Ordering::Relaxed);
        running.requester.request();
        running.lot();
        assert_eq!(pressure(&mut gate, &mut running.world)?, "normal");
        // The warning lowered by the registry, the module running: after a lot of service, the
        // memory says the pressure it classes now.
        let lowest = *GpuMemorySettings::WARNING_PERMILLE_RANGE.start();
        running.change(
            GpuMemorySettings::WARNING_PERMILLE_NAME,
            SettingValue::Unsigned(u64::from(lowest)),
        )?;
        running.requester.request();
        running.lot();
        assert_eq!(pressure(&mut gate, &mut running.world)?, "warning");
        running.stop();
        Ok(())
    }

    /// Fixed (test): the most events a test of the memory reads at once; more fails it, never
    /// cut in silence.
    const EVENTS_HEARD_AT_MOST: usize = 16;

    /// The topics of the memory a test hears, in the rank [`Heard::since`] gives them.
    const MEMORY_TOPICS: [&str; 2] = [PRESSURE_CHANGED.name, TRIMMED.name];

    /// Subscribes to the topics of the memory of `registry` before anything is emitted.
    fn heard_of(registry: &Registry) -> Outcome<Heard> {
        Ok(Heard::of(registry, &MEMORY_TOPICS)?)
    }

    /// The events of the memory `heard` since the last call, in their order: the name of the
    /// topic and the words.
    fn heard_since(heard: &mut Heard, registry: &Registry) -> Vec<(&'static str, EventPayload)> {
        heard
            .since(registry, EVENTS_HEARD_AT_MOST)
            .into_iter()
            .map(|(rank, words)| (MEMORY_TOPICS[rank], words))
            .collect()
    }

    /// The events of `gpu.memory.trimmed` `heard` since the last call: their words.
    fn trimmed_heard(heard: &mut Heard, registry: &Registry) -> Vec<EventPayload> {
        heard_since(heard, registry)
            .into_iter()
            .filter(|(name, _)| *name == TRIMMED.name)
            .map(|(_, words)| words)
            .collect()
    }

    /// `words`, the rest 0.
    fn words(said: &[u64]) -> EventPayload {
        let mut words = [0; EVENT_PAYLOAD_WORDS];
        words[..said.len()].copy_from_slice(said);
        words
    }

    /// The budget the devices of `budget_pressed` read.
    static PRESSED_BUDGET: AtomicU64 = AtomicU64::new(SIMULATED_BUDGET_BYTES);

    /// A card whose budget a test lowers from outside the device.
    fn budget_pressed(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(budget_read_from(&PRESSED_BUDGET)))
    }

    static PRESSED: GpuModule = GpuModule::new(&[realization(budget_pressed)], None);
    static P_PRESSED: PresentModule = present(&PRESSED);

    /// Fixed (test): a budget under anything a device holds.
    const BUDGET_UNDER_ALL: u64 = 1;

    #[test]
    fn a_pressure_change_is_emitted_once() -> Outcome {
        let mut running = ServingHost::start(&P_PRESSED)?;
        let mut heard = heard_of(&running.registry)?;
        // The budget falls under what the device holds: the next lot classes the pressure
        // critical, and says it once, with what classed it.
        PRESSED_BUDGET.store(BUDGET_UNDER_ALL, Ordering::Relaxed);
        running.requester.request();
        running.lot();
        let status = running.device.memory_status();
        let classed = status.used_bytes.unwrap_or(status.taken_bytes);
        let read = u64::from(status.used_bytes.is_some());
        assert_eq!(
            heard_since(&mut heard, &running.registry),
            [(
                PRESSURE_CHANGED.name,
                words(&[2, BUDGET_UNDER_ALL, classed, read])
            )]
        );
        // Unchanged: a lot of service says nothing.
        running.requester.request();
        running.lot();
        assert_eq!(heard_since(&mut heard, &running.registry), []);
        running.stop();
        Ok(())
    }

    /// The budget the devices of `budget_critical` read.
    static CRITICAL_BUDGET: AtomicU64 = AtomicU64::new(SIMULATED_BUDGET_BYTES);

    /// A card whose budget a test lowers from outside the device.
    fn budget_critical(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(budget_read_from(&CRITICAL_BUDGET)))
    }

    static CRITICAL: GpuModule = GpuModule::new(&[realization(budget_critical)], None);
    static P_CRITICAL: PresentModule = present(&CRITICAL);

    #[test]
    fn a_trim_under_critical_pressure_is_emitted() -> Outcome {
        let mut running = ServingHost::start(&P_CRITICAL)?;
        let mut heard = heard_of(&running.registry)?;
        let before = block_emptied(&mut running)?;
        // A critical pressure: the next lot gives the empty block back itself, and says it.
        CRITICAL_BUDGET.store(BUDGET_UNDER_ALL, Ordering::Relaxed);
        running.requester.request();
        running.lot();
        assert_eq!(
            trimmed_heard(&mut heard, &running.registry),
            [words(&[before.block_open_bytes, 0, 0])]
        );
        assert_eq!(running.device.memory_report().blocks, 0);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_trim_by_the_command_is_emitted_once() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let mut gate = running.gate()?;
        let mut heard = heard_of(&running.registry)?;
        let before = block_emptied(&mut running)?;
        let _: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        // The lot the trim asked says it, once.
        running.lot();
        assert_eq!(
            trimmed_heard(&mut heard, &running.registry),
            [words(&[before.block_open_bytes, 0, 1])]
        );
        running.requester.request();
        running.lot();
        assert_eq!(
            trimmed_heard(&mut heard, &running.registry),
            Vec::<EventPayload>::new()
        );
        running.stop();
        Ok(())
    }

    /// Moves the boundary of `world` past its version by a step that writes nothing: what a
    /// write made after it is marked at.
    fn boundary_moved(world: &mut World) -> Outcome {
        let step = VersionRange::after(world.version(), 1);
        world.open_step(
            step,
            StepTime {
                tick: TickIndex(step.start.0),
                anchor: RateAnchor::at_birth(Rate::new(STEPS_PER_SECOND, 1)?),
                variable_step: false,
            },
        )?;
        if world.written_in(step, &NodeSet::with_capacity(0)) {
            return Err("an empty step wrote nothing".into());
        }
        Ok(())
    }

    #[test]
    fn a_service_point_without_a_trim_of_the_command_leaves_the_state_unwritten() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let mut gate = running.gate()?;
        let state = running
            .world
            .types()
            .resources()
            .key_of::<GpuState>()
            .ok_or("the world declares the state of the module")?;
        boundary_moved(&mut running.world)?;
        let written = running.world.resource_version(state);
        // A lot nothing was deposited for: the state is read, never written.
        running.requester.request();
        assert_eq!(running.lot(), 1);
        assert_eq!(running.world.resource_version(state), written);
        // A trim deposited, then the boundary moved: the lot that takes it writes the state.
        block_emptied(&mut running)?;
        let _: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
        boundary_moved(&mut running.world)?;
        let deposited = running.world.resource_version(state);
        running.lot();
        assert!(running.world.resource_version(state) > deposited);
        running.stop();
        Ok(())
    }

    #[test]
    fn two_refused_trims_count_their_block_once() -> Outcome {
        let fewest = GpuRetireSettings {
            capacity: RETIRE_CAPACITY_LOWEST,
        };
        let mut running = ServingHost::start_with(&P_OPENS, vec![Box::new(fewest)])?;
        let mut gate = running.gate()?;
        let mut heard = heard_of(&running.registry)?;
        block_emptied(&mut running)?;
        fill_the_retire_queue(&running.device);
        // Two trims before one lot, each refused the same block.
        for _ in 0..2 {
            let trimmed: TrimReport = gate.result(&mut running.world, TRIM, "{}")?;
            assert_eq!(trimmed.refused_blocks, 1);
        }
        running.lot();
        assert_eq!(
            trimmed_heard(&mut heard, &running.registry),
            [words(&[0, 1, 1])]
        );
        running.stop();
        Ok(())
    }

    /// What the ends of the devices of `ends_unprepared` and of their systems say.
    static UNPREPARED_ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends in `UNPREPARED_ENDS`.
    fn ends_unprepared(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&UNPREPARED_ENDS)))
    }

    static UNPREPARED: GpuModule = GpuModule::new(&[realization(ends_unprepared)], None);
    static P_UNPREPARED: PresentModule = present(&UNPREPARED);

    #[test]
    fn a_registry_without_the_topics_of_the_module_fails_its_preparation() -> Outcome {
        let scheduler = scheduler()?;
        // The registry frozen with the set of the adapters alone.
        let mut builder = test_registry_builder(
            NO_MODULES,
            HostFacts {
                capabilities: Capabilities::GPU,
                ..HostFacts::for_tests()
            },
        );
        builder.add_set(&commands::SET)?;
        let registry = Arc::new(builder.freeze()?);
        let Err(error) = host_of(&P_UNPREPARED, &Start::on(Vec::new()), &scheduler, &registry)
        else {
            panic!("a preparation without the topics of the module passed");
        };
        assert!(
            error
                .to_string()
                .contains(t3dd_command::codes::NOT_FOUND.as_str()),
            "{error}"
        );
        // The device it opened dropped before its system.
        assert_eq!(UNPREPARED_ENDS.taken(), [DEVICE_ENDED, SYSTEM_ENDED]);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_topics_of_the_module_enter_the_registry() -> Outcome {
        let host = ModuleHost::declare(
            &[&P_OPENS],
            NO_MODULES,
            host_values(TEST_DEDICATED_THREADS),
            MonotonicClock::start(),
        )?;
        let mut builder = test_registry_builder(
            NO_MODULES,
            HostFacts {
                capabilities: Capabilities::GPU,
                ..HostFacts::for_tests()
            },
        );
        for (_, declared) in host.declarations() {
            for set in declared.command_sets() {
                builder.add_set(set)?;
            }
        }
        let registry = builder.freeze()?;
        for name in [
            "gpu.memory.pressure_changed",
            "gpu.memory.trimmed",
            "gpu.epoch_stalled",
        ] {
            let payload = registry
                .topic_decls()
                .find(|(decl, _)| decl.name == name)
                .map(|(decl, _)| decl.payload.stable_name);
            assert_eq!(payload, Some("event.words"), "{name}");
        }
        Ok(())
    }

    /// Fixed (format): the command that lists the resources.
    const LIST: &str = GpuResourceListCommand::NAME;
    /// Fixed (format): the command that says one resource.
    const GET: &str = GpuResourceGetCommand::NAME;

    /// The arguments of `gpu.resource.get` for `handle`.
    fn get_args(handle: &str) -> String {
        format!(r#"{{"handle":"{handle}"}}"#)
    }

    /// The handle of a resource of `sort` and of `raw`, as the commands write it.
    fn handle_of(sort: &str, raw: t3dd_base::RawHandle) -> String {
        format!("{sort}:{}v{}", raw.index(), raw.generation())
    }

    /// Fixed (test): the texture `a_resource_is_described_as_it_was_made` makes, each field
    /// apart from the others: its width, height, levels and layers.
    const MADE_SHAPE: (u32, u32, u32, u32) = (64, 32, 3, 2);

    /// A texture of `MADE_SHAPE`, of the account and the name of the buffers of the tests.
    fn made_texture() -> TextureDesc {
        let owned = buffer_desc(256);
        let (width, height, mips, layers) = MADE_SHAPE;
        TextureDesc {
            width,
            height,
            mips,
            layers,
            samples: 1,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION),
            kind: MemoryKind::Device,
            account: owned.account,
            name: owned.name,
        }
    }

    #[test]
    fn a_resource_is_described_as_it_was_made() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let mut gate = running.gate()?;
        let device = Arc::clone(&running.device);
        let owned = buffer_desc(256);
        let (width, height, mips, layers) = MADE_SHAPE;
        let texture = device.create_texture(&made_texture(), None)?;
        let view = view_of(&device, ViewResource::Texture(texture));
        let buffer = device.create_buffer(&owned, None)?;
        drop(device);
        // The texture: its format, its size, its levels, its uses, and the case of its view.
        let handle = handle_of("texture", texture.raw());
        let said: ResourceEntryResult = gate.result(&mut running.world, GET, &get_args(&handle))?;
        assert_eq!(said.entry.handle, handle);
        assert_eq!(said.entry.kind, "texture");
        assert_eq!(said.views, vec![view.raw().index()]);
        assert_eq!(
            said.description,
            Some(DescriptionResult {
                usage: vec!["copy_destination".into(), "shader_read".into()],
                format: Some("rgba16_float".into()),
                width: Some(width),
                height: Some(height),
                mips: Some(mips),
                layers: Some(layers),
                samples: Some(1),
            })
        );
        // A buffer: its uses alone, no view.
        let said: ResourceEntryResult = gate.result(
            &mut running.world,
            GET,
            &get_args(&handle_of("buffer", buffer.raw())),
        )?;
        assert_eq!(
            said.description,
            Some(DescriptionResult {
                usage: vec![
                    "copy_destination".into(),
                    "shader_read".into(),
                    "shader_write".into()
                ],
                ..DescriptionResult::default()
            })
        );
        assert_eq!(said.views, Vec::<u32>::new());
        running.stop();
        Ok(())
    }

    #[test]
    fn a_resource_command_says_its_refusals() -> Outcome {
        // The fewest buffers, so that a slot given back is soon taken again.
        let fewest = GpuHandleSettings {
            max_buffers: Some(OBJECTS_LOWEST),
            ..GpuHandleSettings::default()
        };
        let mut running = ServingHost::start_with(&P_OPENS, vec![Box::new(fewest)])?;
        let mut gate = running.gate()?;
        let device = Arc::clone(&running.device);
        let named = device.create_buffer(&buffer_desc(256), None)?;
        let view = view_of(&device, ViewResource::Buffer(named));
        // Out of the form, the handle of a view and of a sampler included.
        let view_handle = handle_of("view", view.raw());
        for handle in [
            "buffer",
            "buffer:1",
            "buffer:1v0",
            "buffer:+1v1",
            "sampler:0v1",
            view_handle.as_str(),
        ] {
            let refused = gate.answer(
                &mut running.world,
                CallRequest::json(GET, &get_args(handle)),
            )?;
            assert_eq!(
                refused.error_code(),
                Some(t3dd_command::codes::INVALID_ARGUMENTS),
                "{handle}"
            );
        }
        // A buffer destroyed, given back by a lot of service, its slot taken again: not found.
        let gone = device.create_buffer(&buffer_desc(256), None)?;
        device.destroy(DeviceObject::Buffer(gone))?;
        running.lot();
        let mut taken_again = false;
        for _ in 0..OBJECTS_LOWEST {
            let next = device.create_buffer(&buffer_desc(256), None)?;
            if next.raw().index() == gone.raw().index() {
                taken_again = true;
                break;
            }
        }
        assert!(
            taken_again,
            "the slot of the buffer given back is taken again"
        );
        let refused = gate.answer(
            &mut running.world,
            CallRequest::json(GET, &get_args(&handle_of("buffer", gone.raw()))),
        )?;
        assert_eq!(
            refusal_of(&refused).map(|(code, _, hint)| (code, hint)),
            Some((t3dd_command::codes::NOT_FOUND, Some(LIST)))
        );
        // An account no module declared.
        let refused = gate.answer(
            &mut running.world,
            CallRequest::json(LIST, r#"{"account":"no.module.declares.this"}"#),
        )?;
        assert_eq!(
            refusal_of(&refused).map(|(code, _, hint)| (code, hint)),
            Some((
                t3dd_command::codes::NOT_FOUND,
                Some(GpuMemoryStatusCommand::NAME)
            ))
        );
        // A page above the highest bound of its setting: refused by the gate.
        let above = GpuMemorySettings::LIST_LIMIT_RANGE.end() + 1;
        let refused = gate.answer(
            &mut running.world,
            CallRequest::json(LIST, &format!(r#"{{"limit":{above}}}"#)),
        )?;
        assert_eq!(
            refused.error_code(),
            Some(t3dd_command::codes::INVALID_ARGUMENTS)
        );
        drop(device);
        running.stop();
        Ok(())
    }

    /// Fixed (test): the buffers `a_page_of_resources_follows_its_setting` lists.
    const LISTED_BUFFERS: usize = 3;
    /// Fixed (test): the page it sets, under them.
    const PAGE_SET: u64 = 2;

    #[test]
    fn a_page_of_resources_follows_its_setting() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let mut gate = running.gate()?;
        let desc = buffer_desc(256);
        for _ in 0..LISTED_BUFFERS {
            running.device.create_buffer(&desc, None)?;
        }
        // The page set by the registry, the module running.
        running.change(
            GpuMemorySettings::LIST_LIMIT_NAME,
            SettingValue::Unsigned(PAGE_SET),
        )?;
        let account = desc.account.stats().name;
        let page =
            |cursor: u64| format!(r#"{{"kind":"buffer","account":"{account}","cursor":{cursor}}}"#);
        let first: ResourceListResult = gate.result(&mut running.world, LIST, &page(0))?;
        assert_eq!(first.resources.len(), usize::try_from(PAGE_SET)?);
        assert_ne!(first.next_cursor, 0);
        let second: ResourceListResult =
            gate.result(&mut running.world, LIST, &page(first.next_cursor))?;
        assert_eq!(
            first.resources.len() + second.resources.len(),
            LISTED_BUFFERS
        );
        assert_eq!(second.next_cursor, 0);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_dropped_form_asks_the_service() -> Outcome {
        use crate::tape::format::{BufferRange, BufferRef};
        use crate::tape::recorder::{PassHeader, PassRegion};
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let buffer = device.create_buffer(&buffer_desc(16), None)?;
        let header = PassHeader::main(1, PassRegion::without());
        let mut pass = device.begin_copy(&header)?;
        let whole = BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: 16,
        };
        pass.fill_buffer(whole, 1);
        let kept = pass.finish()?.keep()?;
        // Asked as the plan of an image asks it: the service point of the module makes it.
        assert!(kept.ask_form(&device));
        device.ask_kept_service();
        assert_eq!(running.lot(), 1);
        assert!(
            kept.form_guard().is_some(),
            "the form made at the service point"
        );
        assert!(!running.asked());
        // Let go: its form enters the retreat and asks the service, which gives it back.
        drop(kept);
        assert_eq!(device.kept_forms_in_retreat(), 1);
        assert!(running.asked(), "the form let go asks the service");
        assert_eq!(running.lot(), 1);
        assert_eq!(device.kept_forms_in_retreat(), 0, "the form given back");
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_refused_image_deposit_asks_the_service() -> Outcome {
        use crate::encode::tests::{buffer, images, lend_ranked, refused_images, words};
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        let realization = reference(&device);
        let main = device.queues().native(QueueRole::Main);
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let mut images = images(&device, 2, true);
        // The token held: the image deposits its batches, and its drainer asks the service.
        realization.hold_token(main, true);
        device.claim_image_cases(0)?;
        lend_ranked(&device, 2, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 0, "deposited, not refused");
        assert!(running.asked());
        // The token given back: the service point drains the deposit, which the realization
        // refuses.
        realization.hold_token(main, false);
        realization.refuse_next_submission(main);
        assert_eq!(running.lot(), 1);
        assert_eq!(refused_images(&device), 1, "refused at its drain");
        assert_eq!(words(&device, each), [0, 0], "nothing of the image ran");
        // Refused, what its case held is to give back: the service is asked, as for a deposit
        // submitted.
        assert!(running.asked(), "the refused deposit asks the service");
        assert_eq!(running.lot(), 1);
        assert!(!running.asked());
        drop(images);
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_service_point_is_refused_on_a_module_device() -> Outcome {
        let running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        // Its service points are the module's: one played outside it is refused.
        assert!(matches!(
            crate::conformance::service_point(&device),
            Err(GpuError::UsageMismatch { .. })
        ));
        drop(device);
        running.stop();
        Ok(())
    }

    #[test]
    fn a_short_reservation_asks_the_service() -> Outcome {
        let mut running = ServingHost::start(&P_OPENS)?;
        let device = Arc::clone(&running.device);
        // The service of the opening served: nothing is asked.
        running.lot();
        assert!(!running.asked());
        // Two parts wanted, one taken: the cases of the workers come since are made at the next
        // service point, which the claim asks.
        reference(&device).reserve_at_most(1);
        device.image.last_parts.store(2, Ordering::Relaxed);
        device.claim_image_cases(0)?;
        assert_eq!(device.image.reserved_parts.load(Ordering::Relaxed), 1);
        assert!(running.asked(), "a short reservation asks the service");
        assert_eq!(running.lot(), 1);
        // Every part taken: nothing is asked.
        reference(&device).reserve_at_most(ReferenceDevice::RESERVE_ALL);
        device.claim_image_cases(1)?;
        assert_eq!(device.image.reserved_parts.load(Ordering::Relaxed), 2);
        assert!(!running.asked());
        drop(device);
        running.stop();
        Ok(())
    }

    /// The three commands that read the card back, played through the registry as a game plays
    /// them: each prepared at node S2, its job run on the scheduler by the runner the facade
    /// sets, its end put out by node S2 at a later pass.
    #[test]
    fn the_read_commands_run_as_jobs_of_the_registry() -> Outcome {
        use t3dd_command::{StorageAnswer, StorageOp, StoragePath, StorageStart, StorageWake};

        use crate::commands::read::tests::texture_sent;
        use crate::commands::read::{QueueWaitResult, ResourceReadResult, TextureExported};

        let mut running = ServingHost::start(&P_OPENS)?;
        let registry = Arc::clone(&running.registry);
        let runner = running.scheduler.job_runner(Arc::downgrade(&registry));
        assert!(registry.set_runner(Box::new(runner)));
        // The service points of the installation opened the background regions; a texture of
        // 2 × 2 texels sent through a lease, the main queue held: its copy submitted, its value
        // not reached.
        let device = Arc::clone(&running.device);
        let main = device.queues().native(QueueRole::Main);
        reference(&device).hold_queue(main, true);
        let texels: Vec<u8> = (1..=16).collect();
        let mut leased = device.begin_background_region()?;
        let texture = texture_sent(
            &device,
            &mut leased,
            [2, 2],
            TextureUsage::COPY_SOURCE,
            &texels,
        );
        drop(leased);
        let sent = device.last_submitted(main);
        let mut gate = running.gate()?;
        let not_yet: QueueWaitResult = gate.job_result(
            &mut running.world,
            GpuQueueWaitCommand::NAME,
            r#"{"queue":"main","timeout_ms":1}"#,
            TEST_WAIT_LIMIT,
        )?;
        assert!(!not_yet.reached, "the delay passed is an answer");
        assert_eq!(not_yet.value, sent);
        assert!(not_yet.completed < sent);
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, sent);
        let reached: QueueWaitResult = gate.job_result(
            &mut running.world,
            GpuQueueWaitCommand::NAME,
            r#"{"queue":"main","timeout_ms":1000}"#,
            TEST_WAIT_LIMIT,
        )?;
        assert!(reached.reached);
        assert_eq!((reached.value, reached.completed), (sent, sent));
        // The texture read back, its rows tight.
        let handle = handle_of("texture", texture.raw());
        let read: ResourceReadResult = gate.job_result(
            &mut running.world,
            GpuResourceReadCommand::NAME,
            &format!(r#"{{"handle":"{handle}"}}"#),
            TEST_WAIT_LIMIT,
        )?;
        assert_eq!(
            (read.bytes.as_slice(), read.row_bytes),
            (texels.as_slice(), 8)
        );
        // Exported into a file of the storage of the registry.
        let exported: TextureExported = gate.job_result(
            &mut running.world,
            GpuTextureExportCommand::NAME,
            &format!(r#"{{"handle":"{handle}","path":"project:captures/read.png"}}"#),
            TEST_WAIT_LIMIT,
        )?;
        assert_eq!(
            (exported.path.as_str(), exported.width, exported.height),
            ("project:captures/read.png", 2, 2)
        );
        let path = StoragePath::parse(&exported.path).ok_or("the path written")?;
        let StorageStart::Ready(Ok(StorageAnswer::Bytes(file))) = registry
            .storage()
            .begin(StorageOp::Read(&path), StorageWake::NOBODY)
        else {
            return Err("the file written is read back".into());
        };
        assert_eq!(u64::try_from(file.len())?, exported.bytes);
        let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info()?;
        let mut image = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let frame = reader.next_frame(&mut image)?;
        image.truncate(frame.buffer_size());
        assert_eq!(image, texels, "the file holds the texels");
        drop(device);
        running.stop();
        Ok(())
    }

    /// What the ends of the devices of `held_ends_noted` and of their systems say.
    static HELD_ENDS: EndLog = EndLog::new();

    /// A card whose device and system note their ends, and the threads they end on, in
    /// `HELD_ENDS`.
    fn held_ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ends_noted_in(&HELD_ENDS)))
    }

    static HELD_ENDING: GpuModule = GpuModule::new(&[realization(held_ends_noted)], None);
    static P_HELD_ENDING: PresentModule = present(&HELD_ENDING);

    /// Fixed (test): how long the wait of `gpu.queue.wait` lasts while the module stops, far past
    /// what the stop and the end of the watcher take, even on a loaded machine, so that the wait
    /// still holds the device once they are over: the longest `gpu.wait.max_ms` admits by
    /// default.
    const HELD_WAIT_MS: u32 = 10_000;

    /// A strong reference to a device, held on a thread of its own until `let_go`.
    struct HeldElsewhere {
        release: std::sync::mpsc::Sender<()>,
        holder: std::thread::JoinHandle<std::thread::ThreadId>,
    }

    impl HeldElsewhere {
        /// Moves `device` to a thread of its own, which holds it.
        fn hold(device: Arc<GpuDevice>) -> Self {
            let (release, released) = std::sync::mpsc::channel::<()>();
            let holder = std::thread::spawn(move || {
                // A sender dropped lets the device go too.
                let _ = released.recv();
                drop(device);
                std::thread::current().id()
            });
            Self { release, holder }
        }

        /// Lets the device go on its thread: that thread.
        fn let_go(self) -> Outcome<std::thread::ThreadId> {
            self.release.send(())?;
            Ok(self.holder.join().map_err(|_| "the holder ends")?)
        }
    }

    /// The device of the module in `world` as a tool reaches it, `module_device`, and a strong
    /// reference to it held on another thread.
    fn held_by_a_tool(world: &World) -> Outcome<(Weak<GpuDevice>, HeldElsewhere)> {
        let weak = module_device(world).ok_or("the state names the device")?;
        let device = weak.upgrade().ok_or("the device of the module is open")?;
        Ok((weak, HeldElsewhere::hold(device)))
    }

    /// Checks one end of the module while `held`, another thread, holds its device, `weak` naming
    /// it: once the module and its watcher let it go, nothing has ended; let go, the realization
    /// ends, then the system, on that thread.
    fn ends_after_its_holder(held: HeldElsewhere, weak: &Weak<GpuDevice>, end: &str) -> Outcome {
        assert!(held_in_time(weak, 1), "{end}: let go by the module");
        assert_eq!(HELD_ENDS.taken(), Vec::<&str>::new(), "{end}: held");
        let on = held.let_go()?;
        assert_eq!(
            HELD_ENDS.taken_with_threads(),
            [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)],
            "{end}: let go"
        );
        assert!(weak.upgrade().is_none());
        Ok(())
    }

    #[test]
    fn the_system_follows_a_device_held_past_its_module() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        // The stop: the device goes to its watcher, which lets it go and ends.
        let mut host = host_of(
            &P_HELD_ENDING,
            &Start::on(Vec::new()),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let (weak, held) = held_by_a_tool(ctx.world)?;
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        ends_after_its_holder(held, &weak, "at the stop")?;
        // A panic at the service point: the module dropped, then its state taken out.
        let mut host = host_of(
            &P_HELD_ENDING,
            &Start::on(Vec::new()),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let (weak, held) = held_by_a_tool(ctx.world)?;
        HELD_ENDS.panic_at_next_service();
        requester_of(ctx.world)?.request();
        serve_point(&mut host, &mut ctx);
        ends_after_its_holder(held, &weak, "at the panic")?;
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        // The host dropped without a stop: the module dropped, its state left in the world.
        let mut host = host_of(
            &P_HELD_ENDING,
            &Start::on(Vec::new()),
            &scheduler,
            &commands,
        )?;
        let mut world = new_world(&host)?;
        installed(&mut host, &mut world)?;
        let (weak, held) = held_by_a_tool(&world)?;
        drop(host);
        ends_after_its_holder(held, &weak, "at the drop of the host")?;
        scheduler.stop();
        // The step of `gpu.queue.wait` waiting on the scheduler while the module stops: the
        // device ends with that step, on its thread.
        let mut running = ServingHost::start(&P_HELD_ENDING)?;
        let registry = Arc::clone(&running.registry);
        let runner = running.scheduler.job_runner(Arc::downgrade(&registry));
        assert!(registry.set_runner(Box::new(runner)));
        let main = running.device.queues().native(QueueRole::Main);
        let submitted = reference(&running.device).simulate_submission(main);
        running.device.arm_submitted(main, submitted);
        let mut gate = running.gate()?;
        let waiting = gate.answer(
            &mut running.world,
            CallRequest::json(
                GpuQueueWaitCommand::NAME,
                &format!(r#"{{"queue":"main","timeout_ms":{HELD_WAIT_MS}}}"#),
            ),
        )?;
        assert_eq!(waiting.status, Status::Pending);
        let weak = Arc::downgrade(&running.device);
        // The module, the test and the step.
        let _held =
            t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                weak.strong_count() >= 3
            });
        assert_eq!(weak.strong_count(), 3, "the step holds the device");
        let ServingHost {
            device,
            mut host,
            mut world,
            scheduler,
            ..
        } = running;
        drop(device);
        let mut ctx = ServiceContext::main(&mut world);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert!(held_in_time(&weak, 1), "let go by the module");
        assert_eq!(HELD_ENDS.taken(), Vec::<&str>::new(), "held by the step");
        // The card reaches the value, no reference to the device taken here: the step ends
        // within a look of its wait alone, long before its deadline.
        let reached = Instant::now();
        HELD_ENDS.reach_every_value();
        let ends = ends_by(&HELD_ENDS, 2, Instant::now() + TEST_WAIT_LIMIT);
        let took = reached.elapsed();
        assert!(
            took < Duration::from_millis(u64::from(HELD_WAIT_MS) / 2),
            "the step ends once its value is reached: {took:?}"
        );
        let on = ends.first().map(|(_, thread)| *thread);
        let on = on.ok_or("the device ended with the step")?;
        assert_ne!(on, std::thread::current().id(), "on the thread of the step");
        assert_eq!(ends, [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)]);
        assert!(weak.upgrade().is_none());
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_tool_reaches_the_device_of_the_module() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        // Running on the reference: the reference upgrades to the very device the state holds.
        let mut host = host_of(&P_OPENS, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        let weak = module_device(ctx.world).ok_or("a running module names its device")?;
        let reached = weak.upgrade().ok_or("the device of the module is open")?;
        assert!(Arc::ptr_eq(&reached, &device_of(ctx.world)?));
        drop(reached);
        // Stopped: the reference taken before no longer upgrades, and the world, without the
        // state, names no device.
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        assert!(held_in_time(&weak, 0), "closed by its watcher");
        assert!(weak.upgrade().is_none());
        assert!(module_device(&world).is_none(), "the state taken out");
        // A host that opens no device.
        let mut host = host_of(&P_OPENS, &Start::headless_none(), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = installed(&mut host, &mut world)?;
        assert!(module_device(ctx.world).is_none(), "gpu.headless = none");
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }
}

/// The text a refusal of another layer carries, beside its code, never begins with that code:
/// its `Display` writes none, so the refusal says its code once.
fn says_its_text_without_its_code(error: &impl RefusalText) {
    let text = error.text_of();
    assert!(!text.is_empty());
    assert!(!text.starts_with(error.code().as_str()), "{text}");
}

#[test]
fn a_refusal_of_the_scheduler_is_told_without_its_code() {
    says_its_text_without_its_code(&TaskError::Stopping);
}

#[test]
fn a_refusal_of_the_foundation_is_told_without_its_code() {
    says_its_text_without_its_code(&t3dd_base::BaseError::RateZero);
}

#[test]
fn a_refusal_of_the_world_is_told_without_its_code() {
    says_its_text_without_its_code(&t3dd_ecs::EcsError::Stale);
}
