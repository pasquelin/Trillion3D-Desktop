//! What wakes node S3: a lot of service runs only when it has something to do. A switch undone
//! by the shortcut, a recipe given back while none is awaited, and graphs said in force while
//! the module that waits for them still prepares run no lot.

use super::common::{
    Inert, Log, Outcome, Step, TRACK, WITNESS_SYSTEM, Witness, ask, behind, commands,
    launch_target, prepared_host, present, scheduler, until, witness, world,
};
use super::held::HeldGate;
use t3dd_base::EngineError;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PreparedModule,
    PresentModule, ServeLent, ServeReport, ServiceContext,
};

/// A module whose systems shape the graphs and whose preparation waits behind its gate.
struct HeldShaper {
    gate: &'static HeldGate,
}

impl ModuleDefinition for HeldShaper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(&WITNESS_SYSTEM);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.gate.pass()?;
        Ok(Box::new(Inert))
    }
}

/// A lot of service of the main track, as the conductor runs it: only when the board says node
/// S3 has work. Whether it ran, and what it did.
fn lot(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> Option<ServeReport> {
    host.board().pending().then(|| {
        host.serve(
            ctx,
            ServeLent {
                settings: None,
                budget: None,
            },
        )
    })
}

/// Runs the lots asked until none is: how many ran.
fn lots_until_rest(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> Outcome<usize> {
    let mut ran = 0;
    if !until(|| {
        if lot(host, ctx).is_some() {
            ran += 1;
        }
        !host.board().pending()
    }) {
        return Err("node S3 never came to rest".into());
    }
    Ok(ran)
}

static ORDINARY_GATE: HeldGate = HeldGate::new();
static ORDINARY: HeldShaper = HeldShaper {
    gate: &ORDINARY_GATE,
};
static P_ORDINARY: PresentModule = present("ordinary", &[], &ORDINARY);

/// An ordinary switch-on runs two lots: the one that builds its recipe and posts its
/// preparation, and the one that installs it. The facade that compiles the recipe, says its
/// graphs in force and gives it back while the preparation runs asks no lot between the two:
/// the module cannot be installed before its outcome, which wakes node S3 itself.
#[test]
fn an_ordinary_switch_on_runs_two_lots() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_ORDINARY], false, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    host.board().give_recipe_back(launch);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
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
    ORDINARY_GATE.open();
    assert!(between.is_none(), "a lot with nothing to do: {between:?}");
    // The preparation ran, its outcome given.
    assert!(behind(&scheduler)?);
    let last = lot(&mut host, &mut ctx).ok_or("the outcome asks a lot")?;
    assert_eq!(last.installed, 1, "{last:?}");
    assert_eq!(host.board().state_of("ordinary"), Some(ModuleState::On));
    assert!(!host.board().pending());
    scheduler.stop();
    Ok(())
}

static UNDONE_LOG: Log = Log::new();
static UNDONE: Witness = witness("undone_quickly", &UNDONE_LOG);
static P_UNDONE: PresentModule = present("undone_quickly", &[], &UNDONE);

/// A switch-on undone before node S3 took it, on a host that has its recipes: the one lot that
/// says it undone raises the generation in force by the shortcut, and asks no other.
#[test]
fn a_switch_undone_by_the_shortcut_runs_one_lot() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_UNDONE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    host.board().give_recipe_back(launch);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    lots_until_rest(&mut host, &mut ctx)?;
    ask(&host, "undone_quickly", true, 8)?;
    ask(&host, "undone_quickly", false, 9)?;
    let undone = lot(&mut host, &mut ctx).ok_or("the switches ask a lot")?;
    assert!(!undone.recipe_built, "{undone:?}");
    assert_eq!(
        host.board().generation_in_force(),
        host.board().wanted_generation()
    );
    assert!(!host.board().pending(), "a lot with nothing to do");
    assert_eq!(
        host.board().state_of("undone_quickly"),
        Some(ModuleState::Off)
    );
    assert!(UNDONE_LOG.of(Step::Prepare).is_empty());
    scheduler.stop();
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
        track: TRACK,
        world: &mut world,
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
    Ok(())
}
