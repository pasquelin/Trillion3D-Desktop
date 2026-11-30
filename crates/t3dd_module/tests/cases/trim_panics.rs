//! Two panics in one trim, a module and one that requires it: each is torn down for its own
//! panic — dropped without its `stop`, said and counted —, the one that requires the other
//! first.

use core::sync::atomic::{AtomicUsize, Ordering};

use super::common::{
    CAUSE_FAILURE, Heard, Outcome, TRACK, closed, head_of, install_launch, present, said_host,
    scheduler, serve, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, codes,
};

/// A module whose trim panics, and which counts its stops.
struct Brittle {
    stops: &'static AtomicUsize,
}

impl ModuleDefinition for Brittle {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Self { stops: self.stops }))
    }
}

impl PreparedModule for Brittle {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Brittle {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {
        panic!("the trim panics on purpose");
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        self.stops.fetch_add(1, Ordering::Relaxed);
    }
}

static BASE_STOPS: AtomicUsize = AtomicUsize::new(0);
static BASE: Brittle = Brittle { stops: &BASE_STOPS };
static P_BASE: PresentModule = present("brittle_base", &[], &BASE);
static CHILD_STOPS: AtomicUsize = AtomicUsize::new(0);
static CHILD: Brittle = Brittle {
    stops: &CHILD_STOPS,
};
static P_CHILD: PresentModule = present("brittle_child", &["brittle_base"], &CHILD);

/// A module and the one that requires it both panic in the same trim: the next pass tears down
/// each for its panic, the one that requires the other first, neither stopped; two failures
/// counted, two stops said with the code of a panic.
#[test]
fn two_panics_in_one_trim_tear_down_both() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_BASE, &P_CHILD], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let base = u64::try_from(host.board().place_of("brittle_base").ok_or("the base")?)?;
    let child = u64::try_from(host.board().place_of("brittle_child").ok_or("the child")?)?;
    let mut trimmed = TrimReport::new();
    host.trim(TrimScope::All, &mut trimmed, None);
    let report = serve(&mut host, &mut ctx);
    assert_eq!(report.failed, 2, "{report:?}");
    for name in ["brittle_base", "brittle_child"] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    assert_eq!(BASE_STOPS.load(Ordering::Relaxed), 0);
    assert_eq!(CHILD_STOPS.load(Ordering::Relaxed), 0);
    let panicked = head_of(codes::PANICKED.as_str());
    let said: Vec<[u64; 3]> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| [words[0], words[4], words[5]])
        .collect();
    assert_eq!(
        said,
        [
            [child, CAUSE_FAILURE, panicked],
            [base, CAUSE_FAILURE, panicked]
        ]
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
