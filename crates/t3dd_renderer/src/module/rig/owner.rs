//! The module that owns the outputs of the tests, as `present` owns those of the windows: it does
//! nothing, but its life gives the service the outputs ask.

use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, MonotonicClock, NO_MODULES};
use t3dd_frame::conductor::OutputId;
use t3dd_module::test_support::{PrepareGiven, TEST_DEDICATED_THREADS, host_values, prepare};
use t3dd_module::{
    ModuleBoard, ModuleDeclarations, ModuleDefinition, ModuleDemand, ModuleHost, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, ServiceRequester, StartOutput,
    StopContext,
};
use t3dd_settings::FactSet;
use t3dd_tasks::Scheduler;

struct OwnerModule;

/// The service the last preparation left.
static LEFT: Mutex<Option<ServiceRequester>> = Mutex::new(None);
/// Held for the time of a preparation: one at a time leaves its service.
static PREPARING: Mutex<()> = Mutex::new(());
static OWNER: OwnerModule = OwnerModule;
static LINE: PresentModule = PresentModule::new(
    ModuleName("render_test_owner"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &OWNER,
);

impl ModuleDefinition for OwnerModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *LEFT.locked() = Some(context.opener().service_requester());
        Ok(Box::new(Self))
    }
}

impl PreparedModule for OwnerModule {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for OwnerModule {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// An owner of outputs: its service, and its host, held so that its life goes on.
pub(super) struct Owner {
    pub(super) service: ServiceRequester,
    board: Arc<ModuleBoard>,
    _host: ModuleHost,
}

impl Owner {
    /// An owner prepared on `scheduler`.
    pub(super) fn on(scheduler: &Scheduler) -> Self {
        let clock = MonotonicClock::start();
        let values = host_values(TEST_DEDICATED_THREADS);
        let mut host = ModuleHost::declare(&[&LINE], NO_MODULES, values, clock)
            .unwrap_or_else(|error| panic!("the host of the owner: {error}"));
        let commands = t3dd_command::test_support::test_registry(&[], Vec::new())
            .unwrap_or_else(|error| panic!("the registry of the owner: {error}"));
        let given = PrepareGiven {
            facts: &FactSet::new(),
            settings: &[],
            clock,
        };
        let one = PREPARING.locked();
        prepare(&mut host, scheduler, &Arc::new(commands), &given, &|_| true)
            .unwrap_or_else(|error| panic!("the owner prepared: {error}"));
        let service = LEFT.locked().take();
        drop(one);
        Self {
            service: service.unwrap_or_else(|| panic!("the service of the owner")),
            board: host.board(),
            _host: host,
        }
    }

    /// Whether its service was asked since the last call.
    pub(super) fn asked(&self) -> bool {
        self.board.take(ModuleDemand::WORK)
    }
}

/// The stage of the output `rank`: no conductor holds it.
pub(super) fn stage(rank: u32) -> (OutputId, u32) {
    let number = u16::try_from(rank).unwrap_or(u16::MAX);
    (OutputId::from_raw(number), 0)
}
