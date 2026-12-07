//! The realizations of the platform, through the preparation of the module as a game takes it
//! (`docs/design/gpu.md` amendment 22 line 8, amendment 25 line 5): on a Mac, `gpu.backend = auto`
//! prepares the module on Metal and publishes its generation as the fact `gpu.api`, and so does
//! `gpu.backend = metal`.
#![cfg(target_os = "macos")]

use std::sync::Arc;

use t3dd_base::{HostKind, HostSet, KnownModule, MonotonicClock};
use t3dd_command::test_support::test_host;
use t3dd_command::{Capabilities, CommandSettingsValues, HostFacts, RegistryBuilder};
use t3dd_gpu::{BackendChoice, GpuSettings};
use t3dd_module::test_support::{
    PrepareGiven, host_values, prepare, present_module, test_scheduler,
};
use t3dd_module::{ModuleHost, ModuleState, PresentModule};
use t3dd_settings::fact_names::GPU_API;
use t3dd_settings::{FactSet, FactValue, SettingSetValue};
use t3dd_topology::test_support::one_level_machine;

/// The directory of the test: no module beyond the one present.
static DIRECTORY: &[KnownModule] = &[];

/// The module `gpu` of the platform, as the generated list of a game names it.
static PRESENT: PresentModule = present_module(
    "gpu",
    &[],
    HostSet::of(&[HostKind::Game]),
    &t3dd_gpu_module::MODULE,
);

/// Fixed (test): the memory allowed to the process of the test, in bytes.
const MEMORY_ALLOWED_BYTES: u64 = 1 << 30;
/// Fixed (test): the cores of the machine given to the scheduler.
const CORES: u16 = 4;
/// Fixed (test): the dedicated threads the modules may open.
const MAX_DEDICATED_THREADS: usize = 8;

/// What the preparation of the module under `backend` published as `gpu.api`; `None` when it
/// blocked the module on the capability of the card, no adapter of the machine at the floor.
fn prepared_api(backend: BackendChoice) -> Option<FactValue> {
    let scheduler =
        test_scheduler(&one_level_machine(CORES)).unwrap_or_else(|error| panic!("{error}"));
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[&PRESENT],
        DIRECTORY,
        host_values(MAX_DEDICATED_THREADS),
        clock,
    )
    .unwrap_or_else(|error| panic!("the module is declared: {error}"));
    let settings = CommandSettingsValues::with_rules(None, MEMORY_ALLOWED_BYTES);
    let mut builder = RegistryBuilder::new(
        DIRECTORY,
        &settings,
        HostFacts {
            capabilities: Capabilities::GPU,
            ..test_host()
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
    let settings: [Box<dyn SettingSetValue>; 1] = [Box::new(chosen)];
    let given = PrepareGiven {
        facts: &FactSet::new(),
        settings: &settings,
        clock,
    };
    prepare(&mut host, &scheduler, &registry, &given, &|_| true)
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
