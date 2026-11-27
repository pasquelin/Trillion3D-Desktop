//! What the test programs of lot L5 share: a bound of time on every test, a machine given
//! rather than read, the settings of a quiet scheduler held as the facade holds it, and a
//! registry with the commands `task.*`, the scheduler published when given.

pub mod bound;

use std::sync::Arc;

pub use bound::within;

use t3dd_base::{HostKind, HostProfile, SessionSeed};
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput,
};
use t3dd_tasks::{Count, Scheduler, SchedulerConfig, SchedulerHandle, TASK_SET, ThrottleConfig};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// A machine given rather than read: one level of `cores` cores.
pub fn one_level(cores: u16) -> CpuTopology {
    given(TopologyDescription::of_levels(
        vec![LevelDescription::cores("performance", cores)],
        128,
        16_384,
    ))
}

/// The topology of `description`.
pub fn given(description: TopologyDescription) -> CpuTopology {
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

/// The settings of a test: two frame workers, one service worker, the probe off.
pub fn quiet() -> SchedulerConfig {
    let defaults = SchedulerConfig::default();
    SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        throttle: ThrottleConfig {
            probe: false,
            ..defaults.throttle
        },
        ..defaults
    }
}

/// A scheduler of `config` on `topology`, held as the facade holds it.
pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Arc<Scheduler> {
    match Scheduler::start(config, topology) {
        Ok(scheduler) => Arc::new(scheduler),
        Err(error) => panic!("the scheduler starts: {error}"),
    }
}

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x51),
        steps_per_second: 120,
        project_fingerprint: 0x7a5c,
    }
}

/// A registry with the commands `task.*`, and the scheduler published when given.
pub fn registry(scheduler: Option<&Arc<Scheduler>>) -> Registry {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(&[], &settings, host());
    if let Err(error) = builder.add_set(&TASK_SET) {
        panic!("the set of the domain `task` is taken: {error}");
    }
    if let Some(scheduler) = scheduler
        && let Err(error) = builder.publish(Box::new(SchedulerHandle::new(scheduler)))
    {
        panic!("the scheduler is published: {error}");
    }
    match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}
