//! What a host gives back when it is dropped: its board, with the recipes of the graphs it
//! holds, so that a session of the game started then stopped in the same program leaves
//! nothing behind.

use std::sync::Arc;
use t3dd_base::test_support::Outcome;

use super::common::{
    Log, Witness, commands, launch_target, prepared_host, present, scheduler, witness, world,
};
use t3dd_module::PresentModule;

static KEPT_LOG: Log = Log::new();
static KEPT: Witness = witness("kept_recipe", &KEPT_LOG);
static P_KEPT: PresentModule = present("kept_recipe", &[], &KEPT);

/// A host dropped once the recipe of the launch came back gives its board back: the recipes
/// it holds no longer hold the board, and nothing else does.
#[test]
fn a_host_dropped_after_a_recipe_given_back_gives_its_board_back() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let world = world()?;
    let mut host = prepared_host(&[&P_KEPT], false, &scheduler, &commands)?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.board().give_recipe_back(launch);
    let board = Arc::downgrade(&host.board());
    drop(host);
    scheduler.stop();
    assert!(board.upgrade().is_none());
    Ok(())
}

static LATE_LOG: Log = Log::new();
static LATE: Witness = witness("late_recipe", &LATE_LOG);
static P_LATE: PresentModule = present("late_recipe", &[], &LATE);

/// A recipe given back once its host is dropped — a compilation that ended after the stop of
/// the session — drops as it comes: the board is given back with the last hold on it.
#[test]
fn a_recipe_given_back_after_its_host_dropped_gives_the_board_back() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let world = world()?;
    let mut host = prepared_host(&[&P_LATE], false, &scheduler, &commands)?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    let board = host.board();
    let weak = Arc::downgrade(&board);
    drop(host);
    board.give_recipe_back(launch);
    drop(board);
    scheduler.stop();
    assert!(weak.upgrade().is_none());
    Ok(())
}
