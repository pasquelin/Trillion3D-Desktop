//! When a recipe of graphs is in flight: from its building until its graphs come in force or
//! are refused. A refusal that fails no switch-on leaves no recipe in flight, so that a switch
//! undone afterwards still takes the shortcut, with no recipe built.

use super::common::{
    Log, Step, Witness, ask, closed, commands, launch_in_force, prepared_host, present, scheduler,
    serve, serve_only, until, witness, world,
};
use t3dd_base::TrackId;
use t3dd_base::test_support::Outcome;
use t3dd_module::{ModuleState, PresentModule, ServiceContext, codes};

static STAYING_LOG: Log = Log::new();
static STAYING: Witness = witness("staying", &STAYING_LOG);
static P_STAYING: PresentModule = present("staying", &[], &STAYING);
static LEAVING_LOG: Log = Log::new();
static LEAVING: Witness = witness("leaving", &LEAVING_LOG);
static P_LEAVING: PresentModule = present("leaving", &[], &LEAVING);

/// A module switched off, whose recipe without it is refused — no switch-on waited for it —,
/// then switched on again: the set wanted is the set in force, nothing is in flight, and the
/// pass takes the shortcut, raising the generation in force without a recipe.
#[test]
fn a_refusal_that_fails_nothing_leaves_no_recipe_in_flight() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_STAYING, &P_LEAVING], true, &scheduler, &commands)?;
    let mut world = world()?;
    launch_in_force(&mut host, &world)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert_eq!(serve(&mut host, &mut ctx).installed, 2);
    ask(&host, "leaving", false, 13)?;
    let stopped = serve_only(&mut host, &mut ctx);
    assert_eq!(stopped.stopped, 1, "{stopped:?}");
    assert!(stopped.recipe_built, "{stopped:?}");
    let without = host
        .board()
        .take_recipe()
        .ok_or("the recipe without the module")?;
    host.graphs_refused(without.generation(), codes::GRAPHS_REFUSED);
    host.board().give_recipe_back(without);
    ask(&host, "leaving", true, 14)?;
    let undone = serve_only(&mut host, &mut ctx);
    assert!(!undone.recipe_built, "{undone:?}");
    assert_eq!(
        host.board().generation_in_force(),
        host.board().wanted_generation()
    );
    // Its preparation posted by that pass: the launch prepared it once, the pass again.
    assert_eq!(
        host.board().state_of("leaving"),
        Some(ModuleState::Starting)
    );
    assert!(until(|| LEAVING_LOG.of(Step::Prepare).len() == 2));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
