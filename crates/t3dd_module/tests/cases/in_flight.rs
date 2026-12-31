//! When a recipe of graphs is in flight: from its building until its graphs come in force or
//! are refused. A refusal that fails no switch-on leaves no recipe in flight, so that a switch
//! undone afterwards still takes the shortcut, with no recipe built.

use super::common::{
    Bench, Log, Step, Witness, ask, launch_in_force, present, serve, serve_only, until, witness,
};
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
    let mut bench = Bench::prepared(&[&P_STAYING, &P_LEAVING], true)?;
    launch_in_force(&mut bench.host, &bench.world)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    assert_eq!(serve(&mut bench.host, &mut ctx).installed, 2);
    ask(&bench.host, "leaving", false, 13)?;
    let stopped = serve_only(&mut bench.host, &mut ctx);
    assert_eq!(stopped.stopped, 1, "{stopped:?}");
    assert!(stopped.recipe_built, "{stopped:?}");
    let without = bench
        .host
        .board()
        .take_recipe()
        .ok_or("the recipe without the module")?;
    bench
        .host
        .graphs_refused(without.generation(), codes::GRAPHS_REFUSED);
    bench.host.board().give_recipe_back(without);
    ask(&bench.host, "leaving", true, 14)?;
    let undone = serve_only(&mut bench.host, &mut ctx);
    assert!(!undone.recipe_built, "{undone:?}");
    assert_eq!(
        bench.host.board().generation_in_force(),
        bench.host.board().wanted_generation()
    );
    // Its preparation posted by that pass: the launch prepared it once, the pass again.
    assert_eq!(
        bench.host.board().state_of("leaving"),
        Some(ModuleState::Starting)
    );
    assert!(until(|| LEAVING_LOG.of(Step::Prepare).len() == 2));
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}
