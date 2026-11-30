//! The generations of the graphs of the modules (docs/design/core.md §3.7): a module asked on is
//! installed only once the graphs in force reach the generation of its switch, whichever comes
//! first, its preparation or its graphs; asked off, it stops without waiting for a graph; the
//! generation in force never goes down; graphs refused fail the switch-ons that wait for them;
//! a switch undone before node S3 restores the state.

use core::sync::atomic::{AtomicBool, Ordering};

use super::common::{
    DIRECTORY, Inert, Log, Outcome, Step, TRACK, WITNESS_SYSTEM, Witness, ask, behind,
    board_registry, commands, journal_lines_after, launch_target, prepared_host, present, result,
    scheduler, until, values, witness, world,
};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_ecs::AuthorityCheck;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PreparedModule,
    PresentModule, ServeLent, ServeReport, ServiceContext, codes,
};

/// A service point without the facade: nothing said in force.
fn serve_only(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> ServeReport {
    host.serve(
        ctx,
        ServeLent {
            settings: None,
            budget: None,
        },
    )
}

/// Serves until the outcome of the preparation of `log`'s module, asked on, is taken: the pass
/// that posts the preparation, then, once its outcome is given — the log written, the outcome
/// put in its queue, then the word of work raised —, the one pass that takes it. Whether it was
/// taken, nothing left to do.
fn serve_until_prepared(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>, log: &Log) -> bool {
    serve_only(host, ctx);
    let given = until(|| !log.of(Step::Prepare).is_empty() && host.board().pending());
    serve_only(host, ctx);
    given && !host.board().pending()
}

/// Serves without the facade until `name` runs: its outcome may come after its log says it
/// prepared. Whether it came.
fn serve_only_until_on(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>, name: &str) -> bool {
    until(|| {
        serve_only(host, ctx);
        host.board().state_of(name) == Some(ModuleState::On)
    })
}

static EARLY_LOG: Log = Log::new();
static EARLY: Witness = witness("early", &EARLY_LOG);
static P_EARLY: PresentModule = present("early", &[], &EARLY);

#[test]
fn enable_installs_when_the_preparation_ends_before_the_graphs() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_EARLY], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "early", true, 5)?;
    assert!(serve_until_prepared(&mut host, &mut ctx, &EARLY_LOG));
    // Prepared, its graphs not in force: it waits, and node S3 runs no lot in a loop for it.
    assert_eq!(host.board().state_of("early"), Some(ModuleState::Starting));
    assert!(EARLY_LOG.of(Step::Install).is_empty());
    assert!(!host.board().pending());
    host.graphs_in_force(host.board().wanted_generation());
    assert!(host.board().pending(), "graphs in force wake node S3");
    assert_eq!(serve_only(&mut host, &mut ctx).installed, 1);
    assert_eq!(host.board().state_of("early"), Some(ModuleState::On));
    scheduler.stop();
    Ok(())
}

static LATE_LOG: Log = Log::new();
static LATE: Witness = witness("late", &LATE_LOG);
static P_LATE: PresentModule = present("late", &[], &LATE);

#[test]
fn enable_installs_when_graphs_come_before_the_preparation_ends() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_LATE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "late", true, 6)?;
    // The graphs of its generation are in force before its preparation is even posted.
    host.graphs_in_force(host.board().wanted_generation());
    assert!(until(|| {
        serve_only(&mut host, &mut ctx);
        host.board().state_of("late") == Some(ModuleState::On)
    }));
    assert_eq!(LATE_LOG.of(Step::Install), ["late"]);
    scheduler.stop();
    Ok(())
}

static OFF_LOG: Log = Log::new();
static OFF: Witness = witness("off_one", &OFF_LOG);
static P_OFF: PresentModule = present("off_one", &[], &OFF);

#[test]
fn disable_stops_without_waiting_for_graphs() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_OFF], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.graphs_in_force(1);
    serve_only(&mut host, &mut ctx);
    assert_eq!(host.board().state_of("off_one"), Some(ModuleState::On));
    let in_force = host.board().generation_in_force();
    ask(&host, "off_one", false, 7)?;
    assert_eq!(serve_only(&mut host, &mut ctx).stopped, 1);
    assert_eq!(host.board().state_of("off_one"), Some(ModuleState::Off));
    assert_eq!(host.board().generation_in_force(), in_force);
    scheduler.stop();
    Ok(())
}

#[test]
fn an_older_compilation_never_lowers_the_generation() -> Outcome {
    let mut host = ModuleHost::declare(&[], DIRECTORY, values(), MonotonicClock::start())?;
    host.graphs_in_force(3);
    host.graphs_in_force(2);
    assert_eq!(host.board().generation_in_force(), 3);
    Ok(())
}

static REFUSED_LOG: Log = Log::new();
static REFUSED: Witness = witness("refused", &REFUSED_LOG);
static P_REFUSED: PresentModule = present("refused", &[], &REFUSED);

#[test]
fn a_failed_compilation_fails_its_starts() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_REFUSED], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "refused", true, 8)?;
    assert!(serve_until_prepared(&mut host, &mut ctx, &REFUSED_LOG));
    let wanted = host.board().wanted_generation();
    host.graphs_refused(wanted, codes::GRAPHS_REFUSED);
    // Prepared, it waited for these graphs: off at once, and node S3 woken for the set left.
    assert_eq!(host.board().state_of("refused"), Some(ModuleState::Off));
    assert!(host.board().pending());
    // The module left the set wanted: a generation without it is wanted now.
    assert!(host.board().wanted_generation() > wanted);
    // Graphs said in force later install nothing: the switch-on is over.
    host.graphs_in_force(host.board().wanted_generation());
    serve_only(&mut host, &mut ctx);
    assert!(REFUSED_LOG.of(Step::Install).is_empty());
    scheduler.stop();
    Ok(())
}

static UNDONE_LOG: Log = Log::new();
static UNDONE: Witness = witness("undone", &UNDONE_LOG);
static P_UNDONE: PresentModule = present("undone", &[], &UNDONE);

#[test]
fn an_undone_request_restores_the_state() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_UNDONE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let wanted = host.board().wanted_generation();
    ask(&host, "undone", true, 9)?;
    ask(&host, "undone", false, 10)?;
    // Undone before node S3: each switch changed what is asked and raised the generation
    // wanted, which node S3 settles without a recipe; nothing prepared.
    assert_eq!(host.board().wanted_generation(), wanted + 2);
    serve_only(&mut host, &mut ctx);
    assert_eq!(host.board().state_of("undone"), Some(ModuleState::Off));
    // A preparation posted by that pass would have run before this job.
    assert!(behind(&scheduler)?);
    assert!(UNDONE_LOG.of(Step::Prepare).is_empty());
    assert!(!host.board().pending());
    scheduler.stop();
    Ok(())
}

/// The generation of the recompilation that fails without a module: one no other test
/// refuses.
const FAILED_ALONE: u64 = 77;

/// A recompilation refused while no switch-on waits fails nothing: the refusal is said once
/// for its generation, however often it comes, kept for `module.status`, and the generations
/// wanted and in force stay.
#[test]
fn a_recompilation_failing_without_a_module_is_said() -> Outcome {
    let mut host = ModuleHost::declare(&[], DIRECTORY, values(), MonotonicClock::start())?;
    host.graphs_in_force(FAILED_ALONE - 1);
    let (wanted, in_force) = (
        host.board().wanted_generation(),
        host.board().generation_in_force(),
    );
    let after = t3dd_journal::newest_sequence();
    for _ in 0..2 {
        host.graphs_refused(FAILED_ALONE, codes::GRAPHS_REFUSED);
    }
    let text = format!("the graphs of the generation {FAILED_ALONE} were refused");
    assert_eq!(journal_lines_after(after, &text)?, 1);
    assert_eq!(host.board().wanted_generation(), wanted);
    assert_eq!(host.board().generation_in_force(), in_force);
    refusal_status(&host)?;
    Ok(())
}

/// What `module.status` says of the refusal without a module: its generation and its code.
fn refusal_status(host: &ModuleHost) -> Outcome {
    let registry = board_registry(host, DIRECTORY)?;
    let status: t3dd_module::commands::HostStatus = result(&registry, "module.status", "{}")?;
    assert_eq!(
        (status.refused_generation, status.refused_code.as_str()),
        (FAILED_ALONE, codes::GRAPHS_REFUSED.as_str())
    );
    Ok(())
}

static BARE_LOG: Log = Log::new();
static BARE: Witness = Witness {
    shapes_graphs: false,
    ..witness("bare", &BARE_LOG)
};
static P_BARE: PresentModule = present("bare", &[], &BARE);

/// A module that declares neither a system nor a family changes no graph of the step: asked
/// on, it builds no recipe, the generation in force rises to the one wanted, and it is
/// installed without a compilation.
#[test]
fn enabling_a_module_without_systems_compiles_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_BARE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "bare", true, 4)?;
    let mut built = false;
    assert!(until(|| {
        built |= serve_only(&mut host, &mut ctx).recipe_built;
        built || host.board().state_of("bare") == Some(ModuleState::On)
    }));
    assert!(!built, "a recipe was built for a module without systems");
    assert!(host.board().take_recipe().is_none());
    assert_eq!(
        host.board().generation_in_force(),
        host.board().wanted_generation()
    );
    assert_eq!(BARE_LOG.of(Step::Install), ["bare"]);
    scheduler.stop();
    Ok(())
}

/// The service points the tests of the rest serve, each looked at.
const SERVICE_POINTS_AT_REST: usize = 100;

static PATIENT_LOG: Log = Log::new();
static PATIENT: Witness = witness("patient", &PATIENT_LOG);
static P_PATIENT: PresentModule = present("patient", &[], &PATIENT);

/// A module prepared that waits for the graphs of its generation runs no lot: node S3 does
/// nothing and leaves the word of work down, service point after service point, until the
/// graphs come in force.
#[test]
fn waiting_for_graphs_runs_no_empty_lot() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_PATIENT], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "patient", true, 12)?;
    assert!(serve_until_prepared(&mut host, &mut ctx, &PATIENT_LOG));
    let mut lots_with_work = 0;
    for _ in 0..SERVICE_POINTS_AT_REST {
        if host.board().pending() {
            lots_with_work += 1;
        }
        assert_eq!(serve_only(&mut host, &mut ctx), ServeReport::default());
    }
    assert_eq!(lots_with_work, 0);
    assert_eq!(
        host.board().state_of("patient"),
        Some(ModuleState::Starting)
    );
    host.graphs_in_force(host.board().wanted_generation());
    assert!(host.board().pending());
    assert_eq!(serve_only(&mut host, &mut ctx).installed, 1);
    scheduler.stop();
    Ok(())
}

static CHANGED_MIND_LOG: Log = Log::new();
static CHANGED_MIND: Witness = witness("changed_mind", &CHANGED_MIND_LOG);
static P_CHANGED_MIND: PresentModule = present("changed_mind", &[], &CHANGED_MIND);

/// A switch-on undone before node S3 leaves the set wanted as the set in force: no recipe is
/// built, and the generation in force rises to the one wanted, so that nothing waits.
#[test]
fn an_undone_request_compiles_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_CHANGED_MIND], false, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "changed_mind", true, 13)?;
    ask(&host, "changed_mind", false, 14)?;
    let report = serve_only(&mut host, &mut ctx);
    assert!(!report.recipe_built, "{report:?}");
    assert!(host.board().take_recipe().is_none());
    assert_eq!(
        host.board().generation_in_force(),
        host.board().wanted_generation()
    );
    assert!(behind(&scheduler)?);
    assert!(CHANGED_MIND_LOG.of(Step::Prepare).is_empty());
    scheduler.stop();
    Ok(())
}

static BUILT_LOG: Log = Log::new();
static BUILT_FIRST: Witness = witness("built_first", &BUILT_LOG);
static BUILT_SECOND: Witness = witness("built_second", &BUILT_LOG);
static P_BUILT_FIRST: PresentModule = present("built_first", &[], &BUILT_FIRST);
static P_BUILT_SECOND: PresentModule = present("built_second", &["built_first"], &BUILT_SECOND);

/// Node S3 builds a recipe without allocating: in the spare recipe of the launch, then in the
/// one the facade gave back once compiled.
#[test]
fn building_a_recipe_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_BUILT_FIRST, &P_BUILT_SECOND],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let target = launch_target(&world)?;
    let mut launch = Some(host.launch_recipe(target.clone(), 0)?);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    for (round, give_back) in [("the spare recipe", false), ("a recipe given back", true)] {
        if give_back && let Some(compiled) = launch.take() {
            host.board().give_recipe_back(compiled);
        }
        // The types of the main world changed: a recipe is due.
        host.types_changed(std::sync::Arc::clone(&target.types));
        let mut report = ServeReport::default();
        let counted = allocation_counter::measure(|| {
            report = serve_only(&mut host, &mut ctx);
        });
        assert!(report.recipe_built, "{round}: {report:?}");
        assert_eq!(counted.count_total, 0, "{round}: {counted:?}");
        let built = host
            .board()
            .take_recipe()
            .ok_or("the recipe built is posted")?;
        assert_eq!(built.generation(), host.board().wanted_generation());
    }
    scheduler.stop();
    Ok(())
}

static QUICK_LOG: Log = Log::new();
static QUICK_BASE: Witness = witness("quick_base", &QUICK_LOG);
static QUICK_TOP: Witness = witness("quick_top", &QUICK_LOG);
static P_QUICK_BASE: PresentModule = present("quick_base", &[], &QUICK_BASE);
static P_QUICK_TOP: PresentModule = present("quick_top", &[], &QUICK_TOP);

/// A module switched off, then on again while the recipe of the set without it is in flight:
/// a recipe that carries it is built, and it is installed only once those graphs are in
/// force, never on the graphs in flight, which lack its systems.
#[test]
fn a_quick_off_then_on_keeps_the_module_systems() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_QUICK_BASE, &P_QUICK_TOP], true, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    // Compiled and in force: the facade gives the recipe of the launch back.
    host.board().give_recipe_back(launch);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    serve_only(&mut host, &mut ctx);
    assert_eq!(host.board().state_of("quick_top"), Some(ModuleState::On));
    ask(&host, "quick_top", false, 21)?;
    assert!(serve_only(&mut host, &mut ctx).recipe_built);
    // The facade takes the recipe without the module: it is in flight.
    let without = host
        .board()
        .take_recipe()
        .ok_or("the recipe without the module")?;
    assert_eq!(host.board().state_of("quick_top"), Some(ModuleState::Off));
    ask(&host, "quick_top", true, 22)?;
    let mut built = false;
    assert!(until(|| {
        built |= serve_only(&mut host, &mut ctx).recipe_built;
        QUICK_LOG.of(Step::Prepare).len() >= 3 && !host.board().pending()
    }));
    assert!(built, "a recipe that carries the module is built");
    let with = host
        .board()
        .take_recipe()
        .ok_or("the recipe with the module")?;
    assert!(with.generation() > without.generation());
    // The graphs in flight, without its systems, come in force: it waits for its own.
    host.graphs_in_force(without.generation());
    serve_only(&mut host, &mut ctx);
    assert_eq!(
        host.board().state_of("quick_top"),
        Some(ModuleState::Starting)
    );
    host.graphs_in_force(with.generation());
    assert!(serve_only_until_on(&mut host, &mut ctx, "quick_top"));
    scheduler.stop();
    Ok(())
}

static SPARED_LOG: Log = Log::new();
static SPARED: Witness = witness("spared", &SPARED_LOG);
static SPARED_OTHER: Witness = witness("spared_other", &SPARED_LOG);
static P_SPARED: PresentModule = present("spared", &[], &SPARED);
static P_SPARED_OTHER: PresentModule = present("spared_other", &[], &SPARED_OTHER);

/// A module prepared whose graphs are in force, not yet installed, is not failed by the
/// refusal of the graphs of a later switch-on of another module: only that one fails.
#[test]
fn a_refusal_spares_a_module_whose_graphs_are_in_force() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_SPARED, &P_SPARED_OTHER], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "spared", true, 31)?;
    assert!(serve_until_prepared(&mut host, &mut ctx, &SPARED_LOG));
    // Its graphs come in force; node S3 has not installed it yet.
    host.graphs_in_force(host.board().wanted_generation());
    ask(&host, "spared_other", true, 32)?;
    host.graphs_refused(host.board().wanted_generation(), codes::GRAPHS_REFUSED);
    assert_eq!(
        host.board().state_of("spared_other"),
        Some(ModuleState::Off)
    );
    assert_eq!(host.board().state_of("spared"), Some(ModuleState::Starting));
    assert!(serve_only_until_on(&mut host, &mut ctx, "spared"));
    scheduler.stop();
    Ok(())
}

/// A module with a system whose preparation waits for the test.
struct Held {
    go: &'static AtomicBool,
}

impl ModuleDefinition for Held {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(&WITNESS_SYSTEM);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        until(|| self.go.load(Ordering::Acquire));
        Ok(Box::new(Inert))
    }
}

static HELD_GO: AtomicBool = AtomicBool::new(false);
static HELD: Held = Held { go: &HELD_GO };
static P_HELD: PresentModule = present("held", &[], &HELD);
static NEXT_LOG: Log = Log::new();
static NEXT: Witness = witness("held_next", &NEXT_LOG);
static P_NEXT: PresentModule = present("held_next", &[], &NEXT);

/// Takes the recipe node S3 posted, as the facade does, and gives it back once compiled: its
/// generation.
fn compile_posted(host: &ModuleHost) -> Outcome<u64> {
    let recipe = host.board().take_recipe().ok_or("a recipe is posted")?;
    let generation = recipe.generation();
    host.board().give_recipe_back(recipe);
    Ok(generation)
}

/// A module asked off then on again while its preparation runs, a recipe of another set built
/// in between: what is asked changed, so the generation wanted rises and the next recipe
/// carries the module; it is installed once those graphs are in force, never on the graphs
/// without it.
#[test]
fn a_request_during_preparation_is_in_the_next_recipe() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_HELD, &P_NEXT], false, &scheduler, &commands)?;
    let mut world = world()?;
    let launch = host.launch_recipe(launch_target(&world)?, 0)?;
    host.graphs_in_force(launch.generation());
    host.board().give_recipe_back(launch);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "held", true, 61)?;
    serve_only(&mut host, &mut ctx);
    compile_posted(&host)?;
    ask(&host, "held", false, 62)?;
    ask(&host, "held_next", true, 63)?;
    serve_only(&mut host, &mut ctx);
    let without = compile_posted(&host)?;
    let wanted = host.board().wanted_generation();
    ask(&host, "held", true, 64)?;
    assert!(
        host.board().wanted_generation() > wanted,
        "what is asked changed"
    );
    assert!(serve_only(&mut host, &mut ctx).recipe_built);
    let with = compile_posted(&host)?;
    assert!(with > without);
    HELD_GO.store(true, Ordering::Release);
    host.graphs_in_force(without);
    assert!(until(|| {
        serve_only(&mut host, &mut ctx);
        host.board().state_of("held_next") == Some(ModuleState::On) && !host.board().pending()
    }));
    assert_eq!(host.board().state_of("held"), Some(ModuleState::Starting));
    host.graphs_in_force(with);
    assert!(serve_only_until_on(&mut host, &mut ctx, "held"));
    scheduler.stop();
    Ok(())
}

static AWAITED_LOG: Log = Log::new();
static AWAITED: Witness = witness("awaited", &AWAITED_LOG);
static P_AWAITED: PresentModule = present("awaited", &[], &AWAITED);

/// The mode of authority the main world waits for: a recipe is built for it; a refusal of its
/// graphs leaves it waited, said refused; once the graphs built for it are in force it is no
/// longer waited, and the recipes that follow no longer carry it.
#[test]
fn the_awaited_authority_clears_once_in_force() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_AWAITED], true, &scheduler, &commands)?;
    let registry = board_registry(&host, DIRECTORY)?;
    let mut world = world()?;
    let target = launch_target(&world)?;
    let launch = host.launch_recipe(target.clone(), 0)?;
    host.graphs_in_force(launch.generation());
    host.board().give_recipe_back(launch);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let waited = |registry| -> Outcome<(String, bool)> {
        let status: t3dd_module::commands::HostStatus = result(registry, "module.status", "{}")?;
        Ok((status.authority_waited, status.authority_refused))
    };
    host.board().authority_waits(AuthorityCheck::Remote);
    assert!(serve_only(&mut host, &mut ctx).recipe_built);
    let recipe = host
        .board()
        .take_recipe()
        .ok_or("the recipe for the mode")?;
    assert_eq!(recipe.authority(), Some(AuthorityCheck::Remote));
    host.graphs_refused(recipe.generation(), codes::GRAPHS_REFUSED);
    assert_eq!(waited(&registry)?, ("remote".to_owned(), true));
    host.graphs_in_force(recipe.generation());
    host.board().give_recipe_back(recipe);
    assert_eq!(waited(&registry)?, (String::new(), false));
    assert!(
        !serve_only(&mut host, &mut ctx).recipe_built,
        "nothing more is due"
    );
    host.types_changed(std::sync::Arc::clone(&target.types));
    assert!(serve_only(&mut host, &mut ctx).recipe_built);
    let next = host.board().take_recipe().ok_or("the next recipe")?;
    assert_eq!(next.authority(), None);
    scheduler.stop();
    Ok(())
}

static NEWER_LOG: Log = Log::new();
static NEWER_FIRST: Witness = witness("newer_first", &NEWER_LOG);
static NEWER_SECOND: Witness = witness("newer_second", &NEWER_LOG);
static P_NEWER_FIRST: PresentModule = present("newer_first", &[], &NEWER_FIRST);
static P_NEWER_SECOND: PresentModule = present("newer_second", &[], &NEWER_SECOND);

/// A switch-on whose own generation never comes in force is installed when a newer one does,
/// which carries it too: two switch-ons, the graphs of the second said in force at once.
#[test]
fn a_newer_generation_still_installs() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_NEWER_FIRST, &P_NEWER_SECOND],
        false,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "newer_first", true, 81)?;
    let first = host.board().wanted_generation();
    ask(&host, "newer_second", true, 82)?;
    let second = host.board().wanted_generation();
    assert!(second > first);
    host.graphs_in_force(second);
    assert!(until(|| {
        serve_only(&mut host, &mut ctx);
        ["newer_first", "newer_second"]
            .iter()
            .all(|name| host.board().state_of(name) == Some(ModuleState::On))
    }));
    assert_eq!(host.board().generation_in_force(), second);
    scheduler.stop();
    Ok(())
}

static BACK_LOG: Log = Log::new();
static BACK: Witness = witness("back", &BACK_LOG);
static P_BACK: PresentModule = present("back", &[], &BACK);

/// Both recipes the host makes, given back once compiled before node S3 takes either, are kept:
/// two recipes due after them are built, one in each.
#[test]
fn two_recipes_given_back_are_both_kept() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_BACK], true, &scheduler, &commands)?;
    let mut world = world()?;
    let target = launch_target(&world)?;
    let launch = host.launch_recipe(target.clone(), 0)?;
    host.graphs_in_force(launch.generation());
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.types_changed(std::sync::Arc::clone(&target.types));
    assert!(serve_only(&mut host, &mut ctx).recipe_built);
    let spare = host.board().take_recipe().ok_or("the spare recipe")?;
    host.board().give_recipe_back(launch);
    host.board().give_recipe_back(spare);
    for round in ["the first given back", "the second given back"] {
        host.types_changed(std::sync::Arc::clone(&target.types));
        assert!(serve_only(&mut host, &mut ctx).recipe_built, "{round}");
        host.board().take_recipe().ok_or(round)?;
    }
    scheduler.stop();
    Ok(())
}
