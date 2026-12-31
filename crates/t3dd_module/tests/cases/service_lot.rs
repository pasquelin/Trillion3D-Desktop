//! The share of the service lot node S3 takes
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md
//! §3.7, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! §3.8): it counts from the entry in node S3, never from the start of the lot; at least one unit
//! is done at each pass, so that the work of the modules goes on under a lot whose budget is spent;
//! a unit past its share is said and counted; the trim of the modules, cut by the end of the lot,
//! resumes at its cursor.

use core::time::Duration;
use std::time::Instant;
use t3dd_base::test_support::Outcome;

use super::common::{
    Bench, KeptOpener, Log, SPENT_LOT, Step, Witness, ask, install_launch, present, result,
    scheduler, serve, serve_in, trim_all, until, values, witness,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, NanoDuration, Nanos};
use t3dd_ecs::RoomToFree;
use t3dd_frame::conductor::LotBudget;
use t3dd_module::commands::HostStatus;
use t3dd_module::commands::ModuleStatusCommand;
use t3dd_module::{
    ModuleDefinition, ModuleDemand, ModuleHost, ModuleHostValues, ModuleState, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext,
};

/// Asks every module of `names` off, for the invocation `invocation`.
fn ask_off(host: &ModuleHost, names: &[&str], invocation: u64) -> Outcome {
    for &name in names {
        ask(host, name, false, invocation)?;
    }
    Ok(())
}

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
    let mut bench = Bench::prepared(&[&P_LOADED_A, &P_LOADED_B, &P_LOADED_C], true)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    ask_off(&bench.host, &LOADED, 17)?;
    for lot in 1..=LOADED.len() {
        let report = serve_in(&mut bench.host, &mut ctx, SPENT_LOT);
        assert_eq!(report.stopped, 1, "lot {lot}: {report:?}");
        assert_eq!(LOADED_LOG.of(Step::Stop).len(), lot);
        let left = lot < LOADED.len();
        assert_eq!(report.unfinished, left, "lot {lot}");
        assert_eq!(
            bench.host.board().pending(),
            left,
            "lot {lot}: the next lot is asked"
        );
    }
    assert_eq!(
        LOADED_LOG.of(Step::Stop),
        ["loaded_c", "loaded_b", "loaded_a"]
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

static STARTED_LOG: Log = Log::new();
static STARTED_A: Witness = witness("started_a", &STARTED_LOG);
static STARTED_B: Witness = witness("started_b", &STARTED_LOG);
static STARTED_C: Witness = witness("started_c", &STARTED_LOG);
static P_STARTED_A: PresentModule = present("started_a", &[], &STARTED_A);
static P_STARTED_B: PresentModule = present("started_b", &[], &STARTED_B);
static P_STARTED_C: PresentModule = present("started_c", &[], &STARTED_C);

/// The first pass installs every module of the launch, though its budget is spent: a step played
/// between two installations would run without the systems of the modules left. The passes after
/// it keep to their share.
#[test]
fn the_first_pass_installs_the_whole_launch_past_its_share() -> Outcome {
    let mut bench = Bench::prepared(&[&P_STARTED_A, &P_STARTED_B, &P_STARTED_C], true)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let first = serve_in(&mut bench.host, &mut ctx, SPENT_LOT);
    assert_eq!(first.installed, 3, "{first:?}");
    assert!(!first.unfinished, "{first:?}");
    assert_eq!(
        STARTED_LOG.of(Step::Install),
        ["started_a", "started_b", "started_c"]
    );
    ask_off(&bench.host, &["started_a", "started_b"], 19)?;
    let next = serve_in(&mut bench.host, &mut ctx, SPENT_LOT);
    assert_eq!(next.stopped, 1, "{next:?}");
    assert!(next.unfinished, "{next:?}");
    assert_eq!(serve(&mut bench.host, &mut ctx).stopped, 1);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

static ASKING_LOG: Log = Log::new();

/// A module that asks its service as it is prepared, and writes each `serve` in `ASKING_LOG`.
#[derive(Clone, Copy)]
struct Asking(&'static str);

impl ModuleDefinition for Asking {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(*self))
    }
}

impl PreparedModule for Asking {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Asking {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        ASKING_LOG.write(Step::Serve, self.0);
    }

    t3dd_module::stops_nothing!();
}

static ASKING_A: Asking = Asking("asking_a");
static ASKING_B: Asking = Asking("asking_b");
static ASKING_C: Asking = Asking("asking_c");
static P_ASKING_A: PresentModule = present("asking_a", &[], &ASKING_A);
static P_ASKING_B: PresentModule = present("asking_b", &[], &ASKING_B);
static P_ASKING_C: PresentModule = present("asking_c", &[], &ASKING_C);

/// The first pass plays every service the modules of the launch asked, though its budget is
/// spent: put off, a service would come after a lot of steps, at a step the speed of the machine
/// chooses. Fault seen failing: the services of the first pass kept to the share.
#[test]
fn the_first_pass_plays_the_services_asked_at_the_launch_past_its_share() -> Outcome {
    let mut bench = Bench::prepared(&[&P_ASKING_A, &P_ASKING_B, &P_ASKING_C], true)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let first = serve_in(&mut bench.host, &mut ctx, SPENT_LOT);
    assert_eq!((first.installed, first.served), (3, 3), "{first:?}");
    assert!(!first.unfinished, "{first:?}");
    assert_eq!(
        ASKING_LOG.of(Step::Serve),
        ["asking_a", "asking_b", "asking_c"]
    );
    assert!(bench.close_idle(), "the host kept its board");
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
    let mut bench = Bench::prepared(&[&P_OWN_A, &P_OWN_B, &P_OWN_C], true)?;
    // The clock of the host: that of its registry.
    let clock = bench.commands.clock();
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    let age = NanoDuration::from_duration(LOT_AGE);
    assert!(until(|| clock.now().0 >= age.0));
    ask_off(&bench.host, &OWN, 18)?;
    let lot = LotBudget {
        started: Nanos(0),
        duration: NanoDuration(clock.now().0.saturating_mul(2)),
    };
    let report = serve_in(&mut bench.host, &mut ctx, lot);
    assert_eq!(report.stopped, 3, "{report:?}");
    assert!(!report.unfinished, "{report:?}");
    assert_eq!(OWN_LOG.of(Step::Stop), ["own_c", "own_b", "own_a"]);
    assert!(bench.close_idle(), "the host kept its board");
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
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        OVERLONG_OPENER.keep(context.opener());
        Ok(Box::new(Overlong))
    }
}

impl PreparedModule for Overlong {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Overlong {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        let began = Instant::now();
        while began.elapsed() < OVERLONG_SERVE {
            std::hint::spin_loop();
        }
    }

    t3dd_module::stops_nothing!();
}

static OVERLONG: Overlong = Overlong;
static P_OVERLONG: PresentModule = present("overlong", &[], &OVERLONG);

/// A lot of a microsecond: its share is a quarter of it, which the overlong service passes.
const SHORT_LOT: NanoDuration = NanoDuration(1_000);

/// A unit that lasts past the share of the lot is done — it is the unit of the pass — then
/// said and counted, in the report of the pass and in `module.status`.
#[test]
fn an_overlong_unit_is_said_and_counted() -> Outcome {
    let mut bench = Bench::said(&[&P_OVERLONG])?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    OVERLONG_OPENER.take()?.request_service();
    let lot = LotBudget {
        started: Nanos(0),
        duration: SHORT_LOT,
    };
    let report = serve_in(&mut bench.host, &mut ctx, lot);
    assert_eq!((report.served, report.overran), (1, 1), "{report:?}");
    let status: HostStatus = result(&bench.commands, ModuleStatusCommand::NAME, "{}")?;
    assert_eq!(status.service_overran, 1);
    assert!(bench.end(&[]), "the host kept its board");
    Ok(())
}

/// Fixed (structure): the end of a lot no test reaches.
const FAR_LOT: NanoDuration = NanoDuration::from_millis(60 * 60 * 1000);

/// Fixed (structure): the part of a lot node S3 takes in the test of the lots past their end: less
/// than a unit of `FAR_LOT`, whose end is far.
const TINY_FRACTION: f64 = 1e-12;

static LATE_LOG: Log = Log::new();
static LATE_A: Witness = witness("late_a", &LATE_LOG);
static LATE_B: Witness = witness("late_b", &LATE_LOG);
static LATE_C: Witness = witness("late_c", &LATE_LOG);
static P_LATE_A: PresentModule = present("late_a", &[], &LATE_A);
static P_LATE_B: PresentModule = present("late_b", &[], &LATE_B);
static P_LATE_C: PresentModule = present("late_c", &[], &LATE_C);

/// `module.status` counts late the lot past its own end that left work, never the one cut by its
/// share before that end, nor the one that left nothing: what tells the wait a loaded machine costs
/// from a lot cut by mistake (request 215). Fault seen failing: every lot that left work counted.
#[test]
fn a_lot_past_its_end_that_left_work_is_counted_late() -> Outcome {
    let values = ModuleHostValues {
        install_budget_fraction: TINY_FRACTION,
        ..values()
    };
    let mut bench = Bench::said_on(&[&P_LATE_A, &P_LATE_B, &P_LATE_C], scheduler()?, values)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    ask_off(&bench.host, &["late_a", "late_b", "late_c"], 23)?;
    let far = LotBudget {
        started: bench.commands.clock().now(),
        duration: FAR_LOT,
    };
    for (lot, left, late) in [(far, true, 0), (SPENT_LOT, true, 1), (SPENT_LOT, false, 1)] {
        let report = serve_in(&mut bench.host, &mut ctx, lot);
        assert_eq!(
            (report.stopped, report.unfinished),
            (1, left),
            "{lot:?}: {report:?}"
        );
        let status: HostStatus = result(&bench.commands, ModuleStatusCommand::NAME, "{}")?;
        assert_eq!(status.service_lots_late, late, "{lot:?}: {status:?}");
    }
    assert!(bench.end(&[]), "the host kept its board");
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
    let mut bench = Bench::prepared(&[&P_TRIM_A, &P_TRIM_B, &P_TRIM_C], true)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    let mut report = TrimReport::new();
    let ended = Some(SPENT_LOT.end());
    let expected = [
        (vec!["trim_a"], false),
        (vec!["trim_a", "trim_b"], false),
        (vec!["trim_a", "trim_b", "trim_c"], true),
    ];
    for (trimmed, finished) in expected {
        assert_eq!(trim_all(&mut bench.host, &mut report, ended), finished);
        assert_eq!(TRIM_LOG.of(Step::Trim), trimmed);
        assert_eq!(
            bench
                .host
                .board()
                .demand()
                .contains(ModuleDemand::TRIM_LEFT),
            !finished
        );
    }
    assert!(trim_all(&mut bench.host, &mut report, None));
    assert_eq!(TRIM_LOG.of(Step::Trim).len(), 6);
    assert_eq!(bench.host.board().state_of("trim_a"), Some(ModuleState::On));
    assert!(bench.close_idle(), "the host kept its board");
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
    let mut bench = Bench::prepared(&[&P_SKIP_OFF, &P_SKIP_ON], true)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    ask(&bench.host, "skip_off", false, SKIP_OFF_INVOCATION)?;
    assert_eq!(serve(&mut bench.host, &mut ctx).stopped, 1);
    let mut report = TrimReport::new();
    assert!(trim_all(
        &mut bench.host,
        &mut report,
        Some(SPENT_LOT.end())
    ));
    assert_eq!(SKIP_LOG.of(Step::Trim), ["skip_on"]);
    assert!(
        !bench
            .host
            .board()
            .demand()
            .contains(ModuleDemand::TRIM_LEFT)
    );
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// Fixed (structure): the values the module of the trim keeps room for, a block well past the
/// small boxes the trim makes.
const SHED_ROOM: usize = 4_096;

/// A module whose running value keeps a block of `SHED_ROOM` values in reserve, which its trim
/// gives up whole.
struct Shedding;

/// The running module of [`Shedding`]: the block it keeps.
struct SheddingRunning {
    kept: Vec<u64>,
}

impl ModuleDefinition for Shedding {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(SheddingRunning {
            kept: Vec::with_capacity(SHED_ROOM),
        }))
    }
}

impl PreparedModule for SheddingRunning {
    t3dd_module::installs_as_is!();
}

impl RunningModule for SheddingRunning {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport, gone: &mut RoomToFree) {
        gone.add(Box::new(core::mem::take(&mut self.kept)));
    }

    t3dd_module::stops_nothing!();
}

static SHEDDING: Shedding = Shedding;
static P_SHEDDING: PresentModule = present("shedding", &[], &SHEDDING);

/// The trim of the modules frees nothing where it runs, in the lot of service: the block a module
/// gives up waits in what the trim was given, until whoever holds it lets it go. Fault seen
/// failing: the trim of each module had its own room, dropped once the module trimmed, and the
/// block was freed in the lot.
#[test]
fn a_module_trim_frees_nothing_in_the_lot() -> Outcome {
    let mut bench = Bench::prepared(&[&P_SHEDDING], true)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    install_launch(&mut bench.host, &mut ctx)?;
    let (mut report, mut gone) = (TrimReport::new(), RoomToFree::default());
    let trimmed = allocation_counter::measure(|| {
        assert!(
            bench
                .host
                .trim(TrimScope::All, &mut report, &mut gone, None)
        );
    });
    let frees = i64::try_from(trimmed.count_total)? - trimmed.count_current;
    assert_eq!(frees, 0, "{trimmed:?}");
    assert!(!gone.is_empty(), "the block waits");
    let held = i64::try_from(SHED_ROOM * size_of::<u64>())?;
    let freed = allocation_counter::measure(|| drop(gone)).bytes_current;
    assert!(freed <= -held, "{freed} bytes freed of {held}");
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}
