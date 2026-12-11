//! What the tests of this crate and of the crates whose module runs on a host of the tests share,
//! and nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids
//! shared between crates): the values of a host of the tests, the entry of the generated list of
//! a module, the types the modules of a host declare, and the preparation of its modules, each
//! written once; and what every host of the tests shares: its track, its threads of their own and
//! the bound of a wait on it (core.md amendment 66).

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::{EngineError, HostSet, ModuleName, MonotonicClock, NanoDuration, TrackId};
use t3dd_command::Registry;
use t3dd_ecs::TypeRegistry;
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::Scheduler;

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

/// The track of a host of the tests.
pub const TEST_TRACK: TrackId = TrackId::from_raw(0);
/// Fixed (structure): the threads of their own the modules of a host of the tests may take, far
/// more than a test starts.
pub const TEST_DEDICATED_THREADS: usize = 8;
/// Fixed (structure): the bound of a wait on a host of the tests for something that must come.
/// Only a hang reaches it: a slow machine does not change the result.
pub const TEST_WAIT_LIMIT: Duration = Duration::from_secs(60);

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

/// The types of the world of the tests: those of the modules of `host`, the same the facade
/// declares for them at the launch (`ModuleHost::declare_types`: the components, then the
/// resources of each), before the types are frozen. Without the types of the engine the facade
/// declares first.
pub fn types_of(host: &ModuleHost) -> TypeRegistry {
    let mut types = TypeRegistry::new();
    host.declare_types(&mut types);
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
        // No attachment of its own to play the work on: it sleeps until each outcome.
        &mut || false,
    )?;
    host.attach_commands(Arc::clone(commands));
    Ok(())
}

/// What node S3 does in a lot of the main track that came without the host whose board is
/// `board`, lent `settings`: the sets changed and the waits for a new graph of steps noted for
/// the first lot that lends the host (a fault of the facade, played by the tests).
pub fn lot_without_host(
    board: &crate::ModuleBoard,
    settings: &mut t3dd_settings::commands::SettingsService,
) {
    board.take_missed(Some(settings));
}
