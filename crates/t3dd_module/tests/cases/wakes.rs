//! What wakes node S3: a lot of service runs only when it has something to do. A recipe given
//! back while none is awaited, and graphs said in force while the module that waits for them
//! still prepares, run no lot. (A switch undone by the shortcut: `generations.rs`.)

use super::common::{
    Latch, Latched, Log, Witness, ask, behind, closed, commands, launch_in_force, launch_target,
    prepared_host, present, scheduler, serve_only, until, witness, world,
};
use t3dd_base::TrackId;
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
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let ordinary_latch = ORDINARY_LATCH.held();
    let commands = commands()?;
    let mut host = prepared_host(&[&P_ORDINARY], false, &scheduler, &commands)?;
    let mut world = world()?;
    launch_in_force(&mut host, &world)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    lots_until_rest(&mut host, &mut ctx)?;
    ask(&host, "ordinary", true, 4)?;
    let first = lot(&mut host, &mut ctx).ok_or("the switch-on asks a lot")?;
    assert!(first.recipe_built, "{first:?}");
    // The facade compiles the recipe while the module prepares, says its graphs in force and
    // gives it back.
    let recipe = host
        .board()
        .take_recipe()
        .ok_or("the recipe of the switch-on")?;
    host.graphs_in_force(recipe.generation());
    host.board().give_recipe_back(recipe);
    let between = lot(&mut host, &mut ctx);
    ordinary_latch.open();
    assert!(between.is_none(), "a lot with nothing to do: {between:?}");
    // The preparation ran, its outcome given.
    assert!(behind(&scheduler)?);
    let last = lot(&mut host, &mut ctx).ok_or("the outcome asks a lot")?;
    assert_eq!(last.installed, 1, "{last:?}");
    assert_eq!(host.board().state_of("ordinary"), Some(ModuleState::On));
    assert!(!host.board().pending());
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DUE_LOG: Log = Log::new();
static DUE: Witness = witness("due_recipe", &DUE_LOG);
static P_DUE: PresentModule = present("due_recipe", &[], &DUE);

/// A recipe due while both recipes are out waits for one given back: the one given back then
/// wakes node S3, whose next lot builds the recipe.
#[test]
fn a_recipe_given_back_while_one_is_due_wakes_the_node() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_DUE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    // The spare goes out with a switch-on, the recipe of the launch still at the facade.
    ask(&host, "due_recipe", true, 10)?;
    let built = lot(&mut host, &mut ctx).ok_or("the switch-on asks a lot")?;
    assert!(built.recipe_built, "{built:?}");
    let spare = host.board().take_recipe().ok_or("the spare recipe")?;
    // A recipe is due, and none is home.
    ask(&host, "due_recipe", false, 11)?;
    let waiting = lot(&mut host, &mut ctx).ok_or("the switch-off asks a lot")?;
    assert!(!waiting.recipe_built, "{waiting:?}");
    // The outcome of the preparation given, then taken: nothing else asks a lot.
    assert!(behind(&scheduler)?);
    lots_until_rest(&mut host, &mut ctx)?;
    host.board().give_recipe_back(launch);
    let again = lot(&mut host, &mut ctx).ok_or("the recipe given back asks a lot")?;
    assert!(again.recipe_built, "{again:?}");
    drop(spare);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
