//! The generations of the graphs of the modules (docs/design/core.md §3.7): a module asked on is
//! installed only once the graphs in force reach the generation of its switch, whichever comes
//! first, its preparation or its graphs; asked off, it stops without waiting for a graph; the
//! generation in force never goes down; graphs refused fail the switch-ons that wait for them;
//! a switch undone before node S3 restores the state.

use super::common::{
    DIRECTORY, Log, Outcome, Step, TRACK, Witness, commands, journal_lines_after, launch_target,
    prepared_host, present, scheduler, until, witness, world,
};
use t3dd_module::{
    ModuleHost, ModuleState, PresentModule, ServeLent, ServeReport, ServiceContext, Switch, codes,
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

/// Asks `name` on or off by the board, for the invocation `invocation`.
fn ask(host: &ModuleHost, name: &str, on: bool, invocation: u64) -> Outcome {
    let switch = Switch {
        on,
        cascade: false,
        dry_run: false,
        invocation,
    };
    host.board().request(name, switch)?;
    Ok(())
}

/// Serves until the preparation of `log`'s module has run and its outcome is taken.
fn serve_until_prepared(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    log: &Log,
    count: usize,
) -> bool {
    until(|| {
        serve_only(host, ctx);
        log.of(Step::Prepare).len() >= count && !host.board().pending()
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
    assert!(serve_until_prepared(&mut host, &mut ctx, &EARLY_LOG, 1));
    // Prepared, its graphs not in force: it waits, and node S3 runs no lot in a loop for it.
    assert_eq!(host.state_of("early"), Some(ModuleState::Starting));
    assert!(EARLY_LOG.of(Step::Install).is_empty());
    assert!(!host.board().pending());
    host.graphs_in_force(host.board().wanted_generation());
    assert!(host.board().pending(), "graphs in force wake node S3");
    assert_eq!(serve_only(&mut host, &mut ctx).installed, 1);
    assert_eq!(host.state_of("early"), Some(ModuleState::On));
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
        host.state_of("late") == Some(ModuleState::On)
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
    assert_eq!(host.state_of("off_one"), Some(ModuleState::On));
    let in_force = host.board().generation_in_force();
    ask(&host, "off_one", false, 7)?;
    assert_eq!(serve_only(&mut host, &mut ctx).stopped, 1);
    assert_eq!(host.state_of("off_one"), Some(ModuleState::Off));
    assert_eq!(host.board().generation_in_force(), in_force);
    scheduler.stop();
    Ok(())
}

#[test]
fn an_older_compilation_never_lowers_the_generation() -> Outcome {
    let mut host = ModuleHost::declare(
        &[],
        DIRECTORY,
        super::common::values(),
        t3dd_base::MonotonicClock::start(),
    )?;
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
    assert!(serve_until_prepared(&mut host, &mut ctx, &REFUSED_LOG, 1));
    let wanted = host.board().wanted_generation();
    host.graphs_refused(wanted, codes::GRAPHS_REFUSED);
    assert_eq!(host.state_of("refused"), Some(ModuleState::Off));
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
    // Undone before node S3: no generation wanted beyond the first switch, nothing prepared.
    assert_eq!(host.board().wanted_generation(), wanted + 1);
    serve_only(&mut host, &mut ctx);
    assert_eq!(host.state_of("undone"), Some(ModuleState::Off));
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
    let mut host = ModuleHost::declare(
        &[],
        DIRECTORY,
        super::common::values(),
        t3dd_base::MonotonicClock::start(),
    )?;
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
    let settings = super::common::command_settings();
    let mut builder =
        t3dd_command::RegistryBuilder::new(DIRECTORY, &settings, super::common::host_facts());
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.publish(Box::new(host.board()))?;
    let registry = builder.freeze()?;
    let status: t3dd_module::commands::HostStatus =
        super::common::result(&registry, "module.status", "{}")?;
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
        built || host.state_of("bare") == Some(ModuleState::On)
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
    assert!(serve_until_prepared(&mut host, &mut ctx, &PATIENT_LOG, 1));
    let mut lots_with_work = 0;
    for _ in 0..SERVICE_POINTS_AT_REST {
        if host.board().pending() {
            lots_with_work += 1;
        }
        assert_eq!(serve_only(&mut host, &mut ctx), ServeReport::default());
    }
    assert_eq!(lots_with_work, 0);
    assert_eq!(host.state_of("patient"), Some(ModuleState::Starting));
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
