//! The tests of what the module `gpu` does with the window of loading of the host
//! (core decision 090, row 5 (c); gpu decision 067, row 11): registered to its wakes, it says the
//! loading ended to its device at the first closing, never before, and no other service is needed
//! for it.
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/088-la-fenetre-de-chargement-de-la-facade-toolruns-et-programs.md`
//! - gpu decision 067: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1.md`

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use t3dd_base::test_support::Outcome;
use t3dd_base::{HostKind, HostSet, MonotonicClock, NO_MODULES};
use t3dd_module::test_support::{
    PrepareGiven, SilentLoadingRelay, TEST_DEDICATED_THREADS, host_values,
};
use t3dd_module::{
    LoadingHold, LoadingPhase, LoadingWatch, ModuleDeclarations, ModuleDefinition, ModuleHost,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext, ServiceRequester,
    StartOutput,
};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_tasks::Scheduler;

use super::tests::{commands, device_of, new_world, present, realization, scheduler, serve_point};
use super::*;

/// Fixed (structure): the service points of the host a test plays while the window is held, each
/// a chance for a fault to say the loading ended too early.
const POINTS_WHILE_HELD: usize = 32;

/// What the test and a holder share: whether it says the window done at its service, and its
/// service, asked by the test once it is ready.
struct HolderState {
    ready: AtomicBool,
    service: OnceLock<ServiceRequester>,
}

impl HolderState {
    const fn new() -> Self {
        Self {
            ready: AtomicBool::new(false),
            service: OnceLock::new(),
        }
    }
}

/// A module of the tests that holds the window of loading until the test says it ready.
struct Holder {
    state: &'static HolderState,
}

impl Holder {
    const fn new(state: &'static HolderState) -> Self {
        Self { state }
    }

    /// Says it ready, and asks its service: the one request of the test.
    fn release(&self) {
        self.state.ready.store(true, Ordering::Release);
        if let Some(service) = self.state.service.get() {
            service.request();
        }
    }
}

impl ModuleDefinition for Holder {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let opener = context.opener();
        let _ = self.state.service.set(opener.service_requester());
        Ok(Box::new(HolderPrepared {
            hold: opener.loading_hold()?,
            watch: opener.loading_watch(),
            ready: &self.state.ready,
        }))
    }
}

/// The holder prepared, and running: its hold, its watch.
struct HolderPrepared {
    hold: LoadingHold,
    watch: LoadingWatch,
    ready: &'static AtomicBool,
}

impl PreparedModule for HolderPrepared {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for HolderPrepared {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        if self.ready.load(Ordering::Acquire)
            && let LoadingPhase::Open { epoch } = self.watch.phase()
        {
            self.hold.done(epoch);
        }
    }

    fn stop(self: Box<Self>, _context: &mut t3dd_module::StopContext<'_>) {}
}

/// One card at the floor, on the reference backend: the module opens it.
fn card(_: &BackendOptions) -> Result<Box<dyn crate::backend::GpuBackend>, GpuError> {
    Ok(Box::new(crate::reference::ReferenceBackend::new(vec![
        crate::test_support::adapter(
            CARD_ID,
            AdapterKind::Discrete,
            FloorVerdict::Meets,
            crate::model::identity::ApiFamily::Vulkan,
        ),
    ])))
}

/// Fixed (structure): the identifier of the card of the tests.
const CARD_ID: u64 = 0x1f;

static LOADS: GpuModule = GpuModule::new(&[realization(card)], None);
static P_LOADS: PresentModule = present(&LOADS);

/// A host of the module `gpu` and of `holder`, prepared on `scheduler`, its first window of loading
/// armed as the facade arms it.
fn host_with(holder: &'static PresentModule, scheduler: &Scheduler) -> Outcome<ModuleHost> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[&P_LOADS, holder],
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    )?;
    let settings: Vec<Box<dyn SettingSetValue>> = Vec::new();
    let given = PrepareGiven {
        facts: &FactSet::new(),
        settings: &settings,
        clock,
    };
    t3dd_module::test_support::prepare(&mut host, scheduler, &commands()?, &given, &|_| true)?;
    host.open_first_loading(Box::new(SilentLoadingRelay));
    Ok(host)
}

/// Serves `host` until `done`, at most the wait of a test: whether it came.
fn serve_until(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut done: impl FnMut(&ModuleHost) -> bool,
) -> bool {
    t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        core::time::Duration::ZERO,
        &mut || {
            if done(host) {
                return true;
            }
            serve_point(host, ctx);
            false
        },
    )
}

static HOLDS_FIRST_STATE: HolderState = HolderState::new();
static HOLDS_FIRST: Holder = Holder::new(&HOLDS_FIRST_STATE);
static P_HOLDS_FIRST: PresentModule = PresentModule::new(
    ModuleName("test_holds_first"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &HOLDS_FIRST,
);

/// `first_window_end_marks_loading_done` (core decision 090, row 6 (b)): while a module
/// holds the first window, the device is never told the loading ended, however many service
/// points pass; the window closed, it is. Fault seen failing: the loading said ended before the
/// window closed (at the first service of the module, as at the first shape deposited).
#[test]
fn first_window_end_marks_loading_done() -> Outcome {
    let scheduler = scheduler()?;
    let mut host = host_with(&P_HOLDS_FIRST, &scheduler)?;
    let mut world = new_world(&host)?;
    let mut ctx = ServiceContext::main(&mut world);
    let opened = serve_until(&mut host, &mut ctx, |host| {
        matches!(
            host.board().loading_phase(),
            LoadingPhase::Open { epoch: 1 }
        )
    });
    assert!(opened, "the first window opens once every module runs");
    let device = device_of(ctx.world)?;
    for _ in 0..POINTS_WHILE_HELD {
        serve_point(&mut host, &mut ctx);
        assert!(!device.loading_done(), "held, the loading never ends");
    }
    HOLDS_FIRST.release();
    let marked = serve_until(&mut host, &mut ctx, |_| device.loading_done());
    assert!(marked, "the window closed, the device is told");
    assert_eq!(
        host.board().loading_phase(),
        LoadingPhase::Closed { epoch: 1 }
    );
    drop(device);
    drop(host);
    scheduler.stop();
    Ok(())
}

static HOLDS_ALONE_STATE: HolderState = HolderState::new();
static HOLDS_ALONE: Holder = Holder::new(&HOLDS_ALONE_STATE);
static P_HOLDS_ALONE: PresentModule = PresentModule::new(
    ModuleName("test_holds_alone"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &HOLDS_ALONE,
);

/// `gpu_marks_loading_done_without_other_service` (gpu decision 067, row 11): once the
/// holder said the window done, nothing asks the service of the module `gpu` but the closing of
/// the window; the device is told the loading ended all the same, at the service point after it.
/// Fault seen failing: the module not registered to the wakes of the window, its service never
/// asked, the loading never said ended until the wait of the test ran out.
#[test]
fn gpu_marks_loading_done_without_other_service() -> Outcome {
    let scheduler = scheduler()?;
    let mut host = host_with(&P_HOLDS_ALONE, &scheduler)?;
    let mut world = new_world(&host)?;
    let mut ctx = ServiceContext::main(&mut world);
    // Every module installed and the window open, the host at rest: nothing more is asked.
    let opened = serve_until(&mut host, &mut ctx, |host| {
        matches!(
            host.board().loading_phase(),
            LoadingPhase::Open { epoch: 1 }
        )
    });
    assert!(opened, "the first window opens once every module runs");
    let device = device_of(ctx.world)?;
    let rested = t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        core::time::Duration::ZERO,
        &mut || serve_point(&mut host, &mut ctx).served == 0,
    );
    assert!(rested, "the host comes to rest while the window is held");
    assert!(!device.loading_done());
    HOLDS_ALONE.release();
    let marked = serve_until(&mut host, &mut ctx, |_| device.loading_done());
    assert!(marked, "the closing alone wakes the module gpu");
    drop(device);
    drop(host);
    scheduler.stop();
    Ok(())
}
