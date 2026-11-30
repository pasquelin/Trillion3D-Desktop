//! What `module.describe` says of the last change of a module: kept on the board, read in one
//! load, never by a walk of the history, and still said once the history lost that change.

use std::num::NonZeroUsize;
use std::sync::Arc;

use super::common::{
    DIRECTORY, Log, Outcome, TRACK, Witness, board_registry, closed, present, result, scheduler,
    serve, values, witness, world,
};
use t3dd_base::MonotonicClock;
use t3dd_module::commands::ModuleDescription;
use t3dd_module::{ModuleHost, ModuleHostValues, PrepareInputs, PresentModule, ServiceContext};
use t3dd_settings::FactSet;

static FORGOTTEN_LOG: Log = Log::new();
static FORGOTTEN: Witness = witness("forgotten_first", &FORGOTTEN_LOG);
static P_FORGOTTEN: PresentModule = present("forgotten_first", &[], &FORGOTTEN);
static KEPT_LOG: Log = Log::new();
static KEPT: Witness = witness("kept_last", &KEPT_LOG);
static P_KEPT: PresentModule = present("kept_last", &[], &KEPT);

/// A history of one change keeps only the installation of the second module of the launch: the
/// description of the first still says the start of the host caused its last change.
#[test]
fn the_last_cause_outlives_the_history() -> Outcome {
    let scheduler = scheduler()?;
    let clock = MonotonicClock::start();
    let one_change = ModuleHostValues {
        history_records: NonZeroUsize::MIN,
        ..values()
    };
    let mut host = ModuleHost::declare(&[&P_FORGOTTEN, &P_KEPT], DIRECTORY, one_change, clock)?;
    let commands = Arc::new(board_registry(&host, DIRECTORY)?);
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
        &mut |_| {},
    )?;
    host.attach_commands(Arc::clone(&commands));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    assert_eq!(serve(&mut host, &mut ctx).installed, 2);
    let mut recorded = Vec::new();
    host.board()
        .history()
        .read_after(0, |_, change| recorded.push(change.place));
    assert_eq!(recorded.len(), 1, "the history keeps one change");
    let described: ModuleDescription = result(
        &commands,
        "module.describe",
        r#"{"name":"forgotten_first"}"#,
    )?;
    assert_eq!(described.last_cause, "host_start");
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
