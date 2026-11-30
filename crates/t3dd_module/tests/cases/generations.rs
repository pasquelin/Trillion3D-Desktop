//! The generations of the graphs of the modules (docs/design/core.md §3.7): a module asked on is
//! installed only once the graphs in force reach the generation of its switch, whichever comes
//! first, its preparation or its graphs; asked off, it stops without waiting for a graph; the
//! generation in force never goes down; graphs refused fail the switch-ons that wait for them;
//! a switch undone before node S3 restores the state.

use super::common::{
    DIRECTORY, Log, Outcome, Step, TRACK, Witness, commands, launch_target, prepared_host, present,
    scheduler, until, witness, world,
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
