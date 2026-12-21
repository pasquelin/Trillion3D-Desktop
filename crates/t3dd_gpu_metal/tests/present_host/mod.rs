//! What the tests of the module `gpu` installed by a host share (`tests/presents_alone.rs`,
//! `tests/readiness.rs`, and `sealed_tests` of the library, which includes this file;
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 14): the module on the realization
//! of Metal alone, presented to an editor, declared by a host of the modules whose commands are
//! registered, prepared with the settings of the test, and the world of its state. The crate that
//! includes it names the realization `REALIZATION` at its root.

use std::sync::Arc;

use t3dd_base::NO_MODULES;
use t3dd_base::{HostKind, HostSet, ModuleName, MonotonicClock};
use t3dd_command::test_support::test_registry_builder;
use t3dd_command::{Capabilities, HostFacts};
use t3dd_ecs::World;
use t3dd_ecs::test_support::test_world;
use t3dd_gpu::GpuModule;
use t3dd_module::test_support::{
    self, PrepareGiven, TEST_DEDICATED_THREADS, host_values, types_of,
};
use t3dd_module::{ModuleHost, PresentModule};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::Scheduler;

/// The module `gpu` on the realization of Metal alone.
static MODULE: GpuModule = GpuModule::new(&[crate::REALIZATION], None);
static PRESENT: PresentModule = PresentModule::new(
    ModuleName("gpu"),
    &[],
    HostSet::of(&[HostKind::Editor]),
    &MODULE,
);

/// A host of the module `gpu` alone, its commands registered, prepared on `scheduler` with
/// `settings`, and the world of its state; or what refused, said.
pub fn prepared_present_host(
    scheduler: &Scheduler,
    settings: &[Box<dyn SettingSetValue>],
) -> Result<(ModuleHost, World), String> {
    let mut builder = test_registry_builder(
        NO_MODULES,
        HostFacts {
            capabilities: Capabilities::GPU,
            ..HostFacts::for_tests()
        },
    );
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[&PRESENT],
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    )
    .map_err(|error| format!("the host: {error}"))?;
    for (_, declared) in host.declarations() {
        for set in declared.command_sets() {
            builder
                .add_set(set)
                .map_err(|error| format!("the commands of the module: {error}"))?;
        }
    }
    let commands = Arc::new(
        builder
            .freeze()
            .map_err(|error| format!("the commands: {error}"))?,
    );
    let facts = FactSet::new();
    let given = PrepareGiven {
        facts: &facts,
        settings,
        clock,
    };
    test_support::prepare(&mut host, scheduler, &commands, &given, &|_| true)
        .map_err(|error| format!("the preparation: {error}"))?;
    let world = test_world(types_of(&host)).map_err(|error| format!("the world: {error}"))?;
    Ok((host, world))
}
