//! What the tests of this crate and of the crates whose module runs on a host of the tests share,
//! and nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids
//! shared between crates): the values of a host of the tests, the types the modules of a host
//! declare, and the preparation of its modules, each written once; and the threads of their own
//! of the modules of a host of the tests (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The entry of a module in a list
//! of the tests is `PresentModule::new`, which the crate ships (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{EngineError, ModuleName, MonotonicClock, NanoDuration};
use t3dd_command::Registry;
use t3dd_ecs::TypeRegistry;
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::Scheduler;

use crate::{
    LoadingHeld, LoadingRelay, ModuleBoard, ModuleHost, ModuleHostValues, ModuleStateSettings,
    PrepareInputs, ServiceRequester,
};

/// Fixed (structure): the records of the history of a host of the tests.
const HISTORY_RECORDS: usize = 256;
/// Fixed (structure): the share of a service point the installations of a host of the tests take.
const INSTALL_BUDGET_FRACTION: f64 = 0.25;
/// Fixed (structure): past this, the preparation of a module of the tests is said slow.
const PREPARE_WARN: NanoDuration = NanoDuration(100_000_000);
/// Fixed (structure): the works of the background a module of a host of the tests holds at once,
/// the default the facade declares for `module.background_per_module`.
const TEST_BACKGROUND_PER_MODULE: NonZeroUsize = NonZeroUsize::MIN.saturating_add(15);

/// Fixed (structure): the threads of their own the modules of a host of the tests may take, far
/// more than a test starts.
pub const TEST_DEDICATED_THREADS: usize = 8;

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
        background_per_module: TEST_BACKGROUND_PER_MODULE,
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

/// The ticket of the post `sequence` in the case `case`: what the fake poster of works of the
/// background of another crate's tests gives. The host alone makes the tickets of a shipped build.
pub const fn ticket(case: u32, sequence: u32) -> crate::BackgroundTicket {
    crate::BackgroundTicket::new(case, sequence)
}

/// Fixed (structure): the delay past which the window of loading of a host of the tests is said
/// late, longer than any test: the tests that hear the window late are in this crate.
const TEST_LOADING_LATE_AFTER: NanoDuration = NanoDuration(3_600_000_000_000);

/// What a host of the tests of another crate tells of its window of loading: nothing, the window
/// never said late within a test. The facade gives its own relay (`engine.loading_*`).
#[derive(Debug, Default)]
pub struct SilentLoadingRelay;

impl LoadingRelay for SilentLoadingRelay {
    fn opened(
        &mut self,
        _epoch: u64,
        _kind: t3dd_tasks::WindowKind,
        _registry: Option<&t3dd_settings::SettingsRegistry>,
    ) -> NanoDuration {
        TEST_LOADING_LATE_AFTER
    }

    fn late(&mut self, _epoch: u64, _held: &[LoadingHeld]) {}

    fn late_after(&self) -> NanoDuration {
        TEST_LOADING_LATE_AFTER
    }

    fn closed(&mut self, _epoch: u64, _kind: t3dd_tasks::WindowKind, _lasted: NanoDuration) {}
}

/// What asks a service no module gives: a request does nothing. For what keeps who to ask, tested
/// without a host.
pub fn asks_nobody() -> ServiceRequester {
    ServiceRequester::of(Arc::new(ModuleBoard::of_no_module()), 0, 0)
}
