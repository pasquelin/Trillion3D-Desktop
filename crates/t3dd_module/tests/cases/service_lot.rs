//! The share of the service lot node S3 takes (docs/design/core.md §3.7, `frame.md` §3.8): it
//! counts from the entry in node S3, never from the start of the lot; at least one unit is done
//! at each pass, so that the work of the modules goes on under a lot whose budget is spent; a
//! unit past its share is said and counted; the trim of the modules, cut by the end of the lot,
//! resumes at its cursor.

use core::time::Duration;
use std::time::Instant;

use super::common::{
    KeptOpener, Log, Outcome, Step, TRACK, Witness, ask, closed, commands, install_launch,
    prepared_host, prepared_host_on, present, result, said_host, scheduler, serve, serve_lent,
    until, witness, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, NanoDuration, Nanos};
use t3dd_frame::conductor::LotBudget;
use t3dd_module::commands::HostStatus;
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleDemand, ModuleHost, ModuleState,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServeLent, ServiceContext,
    StartOutput, StopContext,
};

/// Asks every module of `names` off, for the invocation `invocation`.
fn ask_off(host: &ModuleHost, names: &[&str], invocation: u64) -> Outcome {
    for &name in names {
        ask(host, name, false, invocation)?;
    }
    Ok(())
}

/// A service point lent the budget `budget` and no settings service.
fn serve_in(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    budget: LotBudget,
) -> t3dd_module::ServeReport {
    serve_lent(
        host,
        ctx,
        ServeLent {
            settings: None,
            budget: Some(budget),
        },
    )
}

/// A lot whose budget ended long before node S3: it began at the origin of the clock and
/// lasted one nanosecond.
const SPENT_LOT: LotBudget = LotBudget {
    started: Nanos(0),
    duration: NanoDuration(1),
};

static LOADED_LOG: Log = Log::new();
static LOADED_A: Witness = witness("loaded_a", &LOADED_LOG);
static LOADED_B: Witness = witness("loaded_b", &LOADED_LOG);
static LOADED_C: Witness = witness("loaded_c", &LOADED_LOG);
static P_LOADED_A: PresentModule = present("loaded_a", &[], &LOADED_A);
static P_LOADED_B: PresentModule = present("loaded_b", &[], &LOADED_B);
static P_LOADED_C: PresentModule = present("loaded_c", &[], &LOADED_C);
/// The modules of the loaded lot, in the order of the start.
const LOADED: [&str; 3] = ["loaded_a", "loaded_b", "loaded_c"];

/// Under lots whose budget the frame spent before node S3, the work of the modules still goes
/// on, one unit per lot: three stops take three lots, each saying the work left.
#[test]
fn module_work_advances_under_a_loaded_lot() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_LOADED_A, &P_LOADED_B, &P_LOADED_C],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    ask_off(&host, &LOADED, 17)?;
    for lot in 1..=LOADED.len() {
        let report = serve_in(&mut host, &mut ctx, SPENT_LOT);
        assert_eq!(report.stopped, 1, "lot {lot}: {report:?}");
        assert_eq!(LOADED_LOG.of(Step::Stop).len(), lot);
        let left = lot < LOADED.len();
        assert_eq!(report.unfinished, left, "lot {lot}");
        assert_eq!(
            host.board().pending(),
            left,
            "lot {lot}: the next lot is asked"
        );
    }
    assert_eq!(
        LOADED_LOG.of(Step::Stop),
        ["loaded_c", "loaded_b", "loaded_a"]
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Fixed (structure): how long the clock of the test of the deadline runs before its lot, so
/// that the lot began long before node S3 and its share, counted from the start of the lot,
/// would be past: far more than the stops of three modules take on a loaded machine.
const LOT_AGE: Duration = Duration::from_secs(1);

static OWN_LOG: Log = Log::new();
static OWN_A: Witness = witness("own_a", &OWN_LOG);
static OWN_B: Witness = witness("own_b", &OWN_LOG);
static OWN_C: Witness = witness("own_c", &OWN_LOG);
static P_OWN_A: PresentModule = present("own_a", &[], &OWN_A);
static P_OWN_B: PresentModule = present("own_b", &[], &OWN_B);
static P_OWN_C: PresentModule = present("own_c", &[], &OWN_C);
/// The modules of the test of the deadline.
const OWN: [&str; 3] = ["own_a", "own_b", "own_c"];

/// The share of node S3 counts from its own entry: a lot that began at the origin of the clock
/// and lasts twice the time since, entered halfway, gives node S3 a quarter of its budget from
/// now — every stop is done in that pass — though a quarter counted from the start of the lot
/// is already past.
#[test]
fn module_deadline_counts_from_its_own_start() -> Outcome {
    let clock = MonotonicClock::start();
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host_on(
        &[&P_OWN_A, &P_OWN_B, &P_OWN_C],
        true,
        &scheduler,
        &commands,
        clock,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let age = NanoDuration(u64::try_from(LOT_AGE.as_nanos())?);
    assert!(until(|| clock.now().0 >= age.0));
    ask_off(&host, &OWN, 18)?;
    let lot = LotBudget {
        started: Nanos(0),
        duration: NanoDuration(clock.now().0.saturating_mul(2)),
    };
    let report = serve_in(&mut host, &mut ctx, lot);
    assert_eq!(report.stopped, 3, "{report:?}");
    assert!(!report.unfinished, "{report:?}");
    assert_eq!(OWN_LOG.of(Step::Stop), ["own_c", "own_b", "own_a"]);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Fixed (structure): how long the service of the overlong module lasts, far past the share
/// of the lot of its test.
const OVERLONG_SERVE: Duration = Duration::from_millis(1);

/// The opener the overlong module was handed.
static OVERLONG_OPENER: KeptOpener = KeptOpener::new();

/// A module whose service lasts `OVERLONG_SERVE`.
struct Overlong;

impl ModuleDefinition for Overlong {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        OVERLONG_OPENER.keep(context.opener());
        Ok(Box::new(Overlong))
    }
}

impl PreparedModule for Overlong {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Overlong {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        let began = Instant::now();
        while began.elapsed() < OVERLONG_SERVE {
            std::hint::spin_loop();
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static OVERLONG: Overlong = Overlong;
static P_OVERLONG: PresentModule = present("overlong", &[], &OVERLONG);

/// A lot of a microsecond: its share is a quarter of it, which the overlong service passes.
const SHORT_LOT: NanoDuration = NanoDuration(1_000);

/// A unit that lasts past the share of the lot is done — it is the unit of the pass — then
/// said and counted, in the report of the pass and in `module.status`.
#[test]
fn an_overlong_unit_is_said_and_counted() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_OVERLONG], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    OVERLONG_OPENER.take()?.request_service();
    let lot = LotBudget {
        started: Nanos(0),
        duration: SHORT_LOT,
    };
    let report = serve_in(&mut host, &mut ctx, lot);
    assert_eq!((report.served, report.overran), (1, 1), "{report:?}");
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    assert_eq!(status.service_overran, 1);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static TRIM_LOG: Log = Log::new();
static TRIM_A: Witness = witness("trim_a", &TRIM_LOG);
static TRIM_B: Witness = witness("trim_b", &TRIM_LOG);
static TRIM_C: Witness = witness("trim_c", &TRIM_LOG);
static P_TRIM_A: PresentModule = present("trim_a", &[], &TRIM_A);
static P_TRIM_B: PresentModule = present("trim_b", &[], &TRIM_B);
static P_TRIM_C: PresentModule = present("trim_c", &[], &TRIM_C);

/// A trim whose lot ended trims one module, keeps its cursor and says the trim left
/// unfinished; the next trims resume at the cursor, each module once, until the last, which
/// clears the demand; a trim without an end trims them all from the first.
#[test]
fn module_trim_resumes_at_its_cursor() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_TRIM_A, &P_TRIM_B, &P_TRIM_C],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let mut report = TrimReport::new();
    let ended = Some(SPENT_LOT.end());
    let expected = [
        (vec!["trim_a"], false),
        (vec!["trim_a", "trim_b"], false),
        (vec!["trim_a", "trim_b", "trim_c"], true),
    ];
    for (trimmed, finished) in expected {
        assert_eq!(host.trim(TrimScope::All, &mut report, ended), finished);
        assert_eq!(TRIM_LOG.of(Step::Trim), trimmed);
        assert_eq!(
            host.board().demand().contains(ModuleDemand::TRIM_LEFT),
            !finished
        );
    }
    assert!(host.trim(TrimScope::All, &mut report, None));
    assert_eq!(TRIM_LOG.of(Step::Trim).len(), 6);
    assert_eq!(host.board().state_of("trim_a"), Some(ModuleState::On));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SKIP_LOG: Log = Log::new();
static SKIP_OFF: Witness = witness("skip_off", &SKIP_LOG);
static SKIP_ON: Witness = witness("skip_on", &SKIP_LOG);
static P_SKIP_OFF: PresentModule = present("skip_off", &[], &SKIP_OFF);
static P_SKIP_ON: PresentModule = present("skip_on", &[], &SKIP_ON);

/// The invocation that asks the first module off.
const SKIP_OFF_INVOCATION: u64 = 41;

/// A trim whose lot ended passes a module off without a look at the clock: the module running
/// after it is trimmed, and the trim, finished, says nothing left.
#[test]
fn a_trim_passes_a_module_off_without_counting_it() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_SKIP_OFF, &P_SKIP_ON], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    ask(&host, "skip_off", false, SKIP_OFF_INVOCATION)?;
    assert_eq!(serve(&mut host, &mut ctx).stopped, 1);
    let mut report = TrimReport::new();
    assert!(host.trim(TrimScope::All, &mut report, Some(SPENT_LOT.end())));
    assert_eq!(SKIP_LOG.of(Step::Trim), ["skip_on"]);
    assert!(!host.board().demand().contains(ModuleDemand::TRIM_LEFT));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
