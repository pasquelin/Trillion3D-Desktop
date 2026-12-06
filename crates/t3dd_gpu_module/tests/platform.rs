//! The realizations of the platform, through the preparation of the module as a game takes it
//! (`docs/design/gpu.md` amendment 22 line 8, amendment 25 line 5): on a Mac, `gpu.backend = auto`
//! prepares the module on Metal and publishes its generation as the fact `gpu.api`, and so does
//! `gpu.backend = metal`.
#![cfg(target_os = "macos")]

use std::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{
    HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock, NanoDuration,
    SessionSeed,
};
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, RegistryBuilder, ShippedOutput,
};
use t3dd_gpu::{BackendChoice, GpuSettings};
use t3dd_module::{
    FINGERPRINT_PART_BYTES, InitialState, LoadFingerprint, ModuleHost, ModuleHostValues,
    ModuleState, ModuleStateSettings, PrepareInputs, PresentModule,
};
use t3dd_settings::fact_names::GPU_API;
use t3dd_settings::{FactSet, FactValue};
use t3dd_tasks::{Count, NativeThreads, Scheduler, SchedulerConfig};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The directory of the test: no module beyond the one present.
static DIRECTORY: &[KnownModule] = &[];

/// The module `gpu` of the platform, as the generated list of a game names it.
static PRESENT: PresentModule = PresentModule {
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
    module: &t3dd_gpu_module::MODULE,
    reloadable: false,
    fingerprint: LoadFingerprint {
        toolchain: [0; FINGERPRINT_PART_BYTES],
        build_options: [0; FINGERPRINT_PART_BYTES],
        api_catalog: [0; FINGERPRINT_PART_BYTES],
    },
};

/// Fixed (test): the memory allowed to the process of the test, in bytes.
const MEMORY_ALLOWED_BYTES: u64 = 1 << 30;
/// Fixed (test): the steps a second of the main track plays.
const STEPS_PER_SECOND: u32 = 120;
/// Fixed (test): the records of the history of the host.
const HISTORY_RECORDS: usize = 256;
/// Fixed (test): the share of the budget of an installation.
const INSTALL_BUDGET_FRACTION: f64 = 0.25;
/// Fixed (test): how long a preparation runs before it is said, in nanoseconds.
const PREPARE_WARN_NS: u64 = 100_000_000;
/// Fixed (test): the dedicated threads the modules may open.
const MAX_DEDICATED_THREADS: usize = 8;
/// Fixed (test): the cores of the machine given to the scheduler, its cache line and page.
const CORES: u16 = 4;
const CACHE_LINE: u32 = 128;
const PAGE: u32 = 16_384;
/// Fixed (test): the stack of a worker, in bytes.
const STACK_BYTES: usize = 256 << 10;

/// The values of the host, at the defaults it declares.
fn values() -> ModuleHostValues {
    let declared = ModuleStateSettings::default();
    let outcomes = usize::try_from(declared.switch_outcomes_kept).unwrap_or(usize::MAX);
    ModuleHostValues {
        history_records: NonZeroUsize::new(HISTORY_RECORDS).unwrap_or(NonZeroUsize::MIN),
        install_budget_fraction: INSTALL_BUDGET_FRACTION,
        prepare_warn: NanoDuration(PREPARE_WARN_NS),
        max_dedicated_threads: MAX_DEDICATED_THREADS,
        switch_requests_per_module: declared.switch_requests_per_module,
        switch_outcomes_kept: NonZeroUsize::new(outcomes).unwrap_or(NonZeroUsize::MIN),
        blocked_reasons_kept: usize::try_from(declared.blocked_reasons_kept).unwrap_or(usize::MAX),
    }
}

/// A scheduler of two workers of frame and one of service, on a machine given rather than read.
fn scheduler() -> Scheduler {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", CORES)],
        CACHE_LINE,
        PAGE,
    );
    let topology = CpuTopology::from_description(&description)
        .unwrap_or_else(|error| panic!("a topology: {error:?}"));
    let config = SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        stack_bytes_frame: STACK_BYTES,
        stack_bytes_service: STACK_BYTES,
        ..SchedulerConfig::default()
    };
    Scheduler::start_with(&config, &topology, Box::new(NativeThreads))
        .unwrap_or_else(|error| panic!("a scheduler: {error:?}"))
}

/// What the preparation of the module under `backend` published as `gpu.api`; `None` when it
/// blocked the module on the capability of the card, no adapter of the machine at the floor.
fn prepared_api(backend: BackendChoice) -> Option<FactValue> {
    let scheduler = scheduler();
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&PRESENT], DIRECTORY, values(), clock)
        .unwrap_or_else(|error| panic!("the module is declared: {error}"));
    let settings = CommandSettingsValues::with_rules(None, MEMORY_ALLOWED_BYTES);
    let mut builder = RegistryBuilder::new(
        DIRECTORY,
        &settings,
        HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::GPU,
            caller_may_wait: true,
            session_seed: SessionSeed(0),
            steps_per_second: STEPS_PER_SECOND,
            project_fingerprint: 0,
        },
    );
    for (_, declared) in host.declarations() {
        for set in declared.command_sets() {
            builder
                .add_set(set)
                .unwrap_or_else(|error| panic!("the commands of the module: {error}"));
        }
    }
    let registry = Arc::new(
        builder
            .freeze()
            .unwrap_or_else(|error| panic!("the registry: {error}")),
    );
    let chosen = GpuSettings {
        backend,
        ..GpuSettings::default()
    };
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| {
            PrepareInputs::new(Arc::clone(&registry), FactSet::new(), clock)
                .with_settings(Box::new(chosen.clone()))
        },
        &mut |_| {},
    )
    .unwrap_or_else(|error| panic!("the module is prepared under {backend:?}: {error}"));
    let mut published = FactSet::new();
    host.board().take_facts(&mut published);
    let api = match published.get(GPU_API) {
        FactValue::Absent => {
            assert_eq!(
                host.board().state_of("gpu"),
                Some(ModuleState::Blocked {
                    capability: "gpu.adapter"
                }),
                "no fact gpu.api, and the module not blocked on the card"
            );
            None
        }
        api => Some(api.clone()),
    };
    drop(host);
    scheduler.stop();
    api
}

/// `auto_takes_metal_on_a_mac_at_the_floor`: `auto`, then `metal`, prepare the module on Metal.
/// Fault seen failing: the line of Metal under the condition of another system, `auto` refused by
/// `gpu.backend_absent`.
#[test]
fn auto_takes_metal_on_a_mac_at_the_floor() {
    for backend in [BackendChoice::Auto, BackendChoice::Metal] {
        let Some(api) = prepared_api(backend) else {
            eprintln!("skipped: no adapter of this machine meets the floor");
            return;
        };
        // The fact names the generation of the API: `metal4`, or `metal3` where Metal 4 is not.
        assert!(
            matches!(&api, FactValue::Text(text) if text.starts_with("metal")),
            "{backend:?}: {api:?}"
        );
    }
}
