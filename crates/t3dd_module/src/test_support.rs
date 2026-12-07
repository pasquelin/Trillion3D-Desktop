//! What the tests of this crate and of the crates whose module runs on a host of the tests share,
//! and nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids
//! shared between crates): the values of a host of the tests, the entry of the generated list of
//! a module, the scheduler of a host of the tests, the types the modules of a host
//! declare, and the preparation of its modules, each written once.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{EngineError, HostSet, ModuleName, MonotonicClock, NanoDuration};
use t3dd_command::Registry;
use t3dd_ecs::TypeRegistry;
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig};
use t3dd_topology::CpuTopology;

use crate::{
    FINGERPRINT_PART_BYTES, InitialState, LoadFingerprint, ModuleDefinition, ModuleHost,
    ModuleHostValues, ModuleStateSettings, PrepareInputs, PresentModule,
};

/// Fixed (structure): the records of the history of a host of the tests.
const HISTORY_RECORDS: usize = 256;
/// Fixed (structure): the share of a service point the installations of a host of the tests take.
const INSTALL_BUDGET_FRACTION: f64 = 0.25;
/// Fixed (structure): past this, the preparation of a module of the tests is said slow.
const PREPARE_WARN: NanoDuration = NanoDuration(100_000_000);
/// Fixed (structure): the stack of each worker of the scheduler of the tests, small so that many
/// fit, and the first arena of a task.
const STACK_BYTES: usize = 256 << 10;
/// Fixed (structure): the first arena of a task of the scheduler of the tests.
const ARENA_BYTES: usize = 64 << 10;

/// The values of a host of the tests, its switches, outcomes and reasons kept at the defaults the
/// host declares (a count past what `usize` holds saturates); at most `max_dedicated_threads`
/// threads of its own to its modules.
pub fn host_values(max_dedicated_threads: usize) -> ModuleHostValues {
    let declared = ModuleStateSettings::default();
    let outcomes = usize::try_from(declared.switch_outcomes_kept).unwrap_or(usize::MAX);
    ModuleHostValues {
        history_records: NonZeroUsize::new(HISTORY_RECORDS).unwrap_or(NonZeroUsize::MIN),
        install_budget_fraction: INSTALL_BUDGET_FRACTION,
        prepare_warn: PREPARE_WARN,
        max_dedicated_threads,
        switch_requests_per_module: declared.switch_requests_per_module,
        switch_outcomes_kept: NonZeroUsize::new(outcomes).unwrap_or(NonZeroUsize::MIN),
        blocked_reasons_kept: usize::try_from(declared.blocked_reasons_kept).unwrap_or(usize::MAX),
    }
}

/// The entry of the generated list for `module`, named `name`, requiring `requires`, on the
/// hosts `hosts`: on from the start, in development and shipped, never reloaded, its fingerprint
/// empty.
pub const fn present_module(
    name: &'static str,
    requires: &'static [&'static str],
    hosts: HostSet,
    module: &'static dyn ModuleDefinition,
) -> PresentModule {
    PresentModule {
        name: ModuleName(name),
        extra_domains: &[],
        requires,
        hosts,
        switch_needs_admin: false,
        needs: &[],
        initial_state: InitialState {
            development: true,
            shipped: true,
        },
        module,
        reloadable: false,
        fingerprint: LoadFingerprint {
            toolchain: [0; FINGERPRINT_PART_BYTES],
            build_options: [0; FINGERPRINT_PART_BYTES],
            api_catalog: [0; FINGERPRINT_PART_BYTES],
        },
    }
}

/// Fixed (structure): the cores of the machine given to the scheduler of the tests.
const CORES: u16 = 4;

/// The scheduler of a host of the tests, on a machine of one level given rather than read: two
/// workers of frame and one of service, small stacks.
pub fn test_scheduler() -> Result<Scheduler, String> {
    let topology = CpuTopology::given_one_level(CORES)
        .map_err(|error| format!("a machine of the tests: {error}"))?;
    let config = SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        max_participants: Count::Set(4),
        stack_bytes_frame: STACK_BYTES,
        stack_bytes_service: STACK_BYTES,
        arena_initial_bytes: Some(ARENA_BYTES),
        ..SchedulerConfig::default()
    };
    Scheduler::start_with(&config, &topology, Box::new(NativeThreads))
        .map_err(|error| format!("the scheduler of the tests: {error}"))
}

/// The types of the world of the tests, as the facade declares them at the launch: the resources
/// each module of `host` declares, before the types are frozen.
pub fn types_of(host: &ModuleHost) -> TypeRegistry {
    let mut types = TypeRegistry::new();
    for (_, declared) in host.declarations() {
        for set in declared.resource_sets() {
            types.declare_resources(set);
        }
    }
    types
}

/// What each preparation of a host of the tests reads: the facts, the copies of the settings,
/// the clock of the engine.
pub struct PrepareGiven<'a> {
    /// The facts each preparation reads.
    pub facts: &'a FactSet,
    /// The copies of the settings each preparation reads.
    pub settings: &'a [Box<dyn SettingSetValue>],
    /// The clock of the engine, the one of the host.
    pub clock: MonotonicClock,
}

/// Prepares `host` on `scheduler`, each preparation reading `commands` and what `given` gives;
/// the modules `on` names start on. The registry is then attached to the host.
pub fn prepare(
    host: &mut ModuleHost,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    given: &PrepareGiven<'_>,
    on: &dyn Fn(ModuleName) -> bool,
) -> Result<(), EngineError> {
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        on,
        &mut |_| {
            given.settings.iter().fold(
                PrepareInputs::new(Arc::clone(commands), given.facts.clone(), given.clock),
                |inputs, copy| inputs.with_settings(copy.clone_set()),
            )
        },
        &mut |_| {},
    )?;
    host.attach_commands(Arc::clone(commands));
    Ok(())
}
