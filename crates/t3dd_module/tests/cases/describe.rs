//! What `module.describe` says of the last change of a module: kept on the board, read in one
//! load, never by a walk of the history, and still said once the history lost that change.

use std::num::NonZeroUsize;
use std::sync::Arc;
use t3dd_base::test_support::Outcome;

use super::common::{
    DIRECTORY, Log, Witness, board_registry, closed, prepare_and_attach, present, result,
    scheduler, serve, values, witness, world,
};
use t3dd_base::{MonotonicClock, TrackId};
use t3dd_module::commands::ModuleDescribeCommand;
use t3dd_module::commands::ModuleDescription;
use t3dd_module::{ModuleHost, ModuleHostValues, PresentModule, ServiceContext};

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
    prepare_and_attach(&mut host, true, &scheduler, &commands, clock)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert_eq!(serve(&mut host, &mut ctx).installed, 2);
    let mut recorded = Vec::new();
    host.board()
        .history()
        .read_after(0, |_, change| recorded.push(change.place));
    let kept = u32::try_from(
        host.board()
            .place_of("kept_last")
            .ok_or("the module kept")?,
    )?;
    assert_eq!(recorded, [kept], "the history keeps the last change only");
    let described: ModuleDescription = result(
        &commands,
        ModuleDescribeCommand::NAME,
        r#"{"name":"forgotten_first"}"#,
    )?;
    assert_eq!(described.last_cause, "host_start");
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
