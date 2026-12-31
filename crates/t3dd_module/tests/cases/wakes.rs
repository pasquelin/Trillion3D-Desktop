//! What wakes node S3: a lot of service runs only when it has something to do. A recipe given
//! back while none is awaited, and graphs said in force while the module that waits for them
//! still prepares, run no lot. (A switch undone by the shortcut: `generations.rs`.)

use super::common::{
    Bench, Latch, Latched, Log, Witness, ask, behind, launch_in_force, launch_target, present,
    serve_only, until, witness,
};
use t3dd_base::test_support::Outcome;
use t3dd_module::{ModuleHost, ModuleState, PresentModule, ServeReport, ServiceContext};

/// A lot of service of the main track, as the conductor runs it: only when the board says node
/// S3 has work. Whether it ran, and what it did.
fn lot(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> Option<ServeReport> {
    host.board().pending().then(|| serve_only(host, ctx))
}

/// Runs the lots asked until none is.
fn lots_until_rest(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> Outcome {
    if !until(|| {
        lot(host, ctx);
        !host.board().pending()
    }) {
        return Err("node S3 never came to rest".into());
    }
    Ok(())
}

static ORDINARY_LATCH: Latch = Latch::new();
static ORDINARY: Latched = Latched {
    latch: &ORDINARY_LATCH,
    shapes_graphs: true,
};
static P_ORDINARY: PresentModule = present("ordinary", &[], &ORDINARY);

/// An ordinary switch-on runs two lots: the one that builds its recipe and posts its
/// preparation, and the one that installs it. The facade that compiles the recipe, says its
/// graphs in force and gives it back while the preparation runs asks no lot between the two:
/// the module cannot be installed before its outcome, which wakes node S3 itself.
#[test]
fn an_ordinary_switch_on_runs_two_lots() -> Outcome {
    let mut bench = Bench::prepared(&[&P_ORDINARY], false)?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let ordinary_latch = ORDINARY_LATCH.held();
    launch_in_force(&mut bench.host, &bench.world)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    lots_until_rest(&mut bench.host, &mut ctx)?;
    ask(&bench.host, "ordinary", true, 4)?;
    let first = lot(&mut bench.host, &mut ctx).ok_or("the switch-on asks a lot")?;
    assert!(first.recipe_built, "{first:?}");
    // The facade compiles the recipe while the module prepares, says its graphs in force and
    // gives it back.
    let recipe = bench
        .host
        .board()
        .take_recipe()
        .ok_or("the recipe of the switch-on")?;
    bench.host.graphs_in_force(recipe.generation());
    bench.host.board().give_recipe_back(recipe);
    let between = lot(&mut bench.host, &mut ctx);
    drop(ordinary_latch);
    assert!(between.is_none(), "a lot with nothing to do: {between:?}");
    // The preparation ran, its outcome given.
    assert!(behind(&bench.scheduler)?);
    let last = lot(&mut bench.host, &mut ctx).ok_or("the outcome asks a lot")?;
    assert_eq!(last.installed, 1, "{last:?}");
    assert_eq!(
        bench.host.board().state_of("ordinary"),
        Some(ModuleState::On)
    );
    assert!(!bench.host.board().pending());
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

static DUE_LOG: Log = Log::new();
static DUE: Witness = witness("due_recipe", &DUE_LOG);
static P_DUE: PresentModule = present("due_recipe", &[], &DUE);

/// A recipe due while both recipes are out waits for one given back: the one given back then
/// wakes node S3, whose next lot builds the recipe.
#[test]
fn a_recipe_given_back_while_one_is_due_wakes_the_node() -> Outcome {
    let mut bench = Bench::prepared(&[&P_DUE], false)?;
    let launch = bench.host.launch_recipe(launch_target(&bench.world)?, 0)?;
    bench.host.graphs_in_force(launch.generation());
    let mut ctx = ServiceContext::main(&mut bench.world);
    // The spare goes out with a switch-on, the recipe of the launch still at the facade.
    ask(&bench.host, "due_recipe", true, 10)?;
    let built = lot(&mut bench.host, &mut ctx).ok_or("the switch-on asks a lot")?;
    assert!(built.recipe_built, "{built:?}");
    let spare = bench.host.board().take_recipe().ok_or("the spare recipe")?;
    // A recipe is due, and none is home.
    ask(&bench.host, "due_recipe", false, 11)?;
    let waiting = lot(&mut bench.host, &mut ctx).ok_or("the switch-off asks a lot")?;
    assert!(!waiting.recipe_built, "{waiting:?}");
    // The outcome of the preparation given, then taken: nothing else asks a lot.
    assert!(behind(&bench.scheduler)?);
    lots_until_rest(&mut bench.host, &mut ctx)?;
    bench.host.board().give_recipe_back(launch);
    let again = lot(&mut bench.host, &mut ctx).ok_or("the recipe given back asks a lot")?;
    assert!(again.recipe_built, "{again:?}");
    drop(spare);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}
