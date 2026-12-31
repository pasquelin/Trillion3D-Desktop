//! The host of the modules `input` and `window` of a test, prepared and served by hand as the facade
//! does, and the loop its door is given: included by path by the tests of the module and by the program
//! that serves two engines from the real loop of the system.

use std::sync::{Arc, Mutex};

use t3dd_base::NO_MODULES;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
use t3dd_base::{HostKind, HostProfile, HostSet, ModuleName, MonotonicClock};
use t3dd_command::{HostFacts, Registry};
use t3dd_module::test_support::{self, PrepareGiven, TEST_DEDICATED_THREADS, host_values};
use t3dd_module::{
    ChangeCause, LeaveAsker, MAIN_THREAD_MODULE, MainThreadDoor, MainThreadLoop, ModuleHost,
    ModuleState, PresentModule, ServeLent, ServiceContext,
};
use t3dd_settings::FactSet;
use t3dd_tasks::test_support::test_scheduler;
use t3dd_topology::CpuTopology;
use t3dd_topology::test_support::TEST_CORES;

static P_INPUT: PresentModule = PresentModule::new(
    t3dd_input::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &t3dd_input::MODULE,
);
/// The loops given the main thread, kept by the door of the tests.
pub(crate) type Given = Arc<Mutex<Vec<Box<dyn MainThreadLoop>>>>;

/// The frozen registry of the commands of `host`, its board published, and a door of the main
/// thread when `door`: what the facade publishes when the conductor leaves the main thread.
pub(crate) fn commands_of(
    host: &ModuleHost,
    door: bool,
) -> Outcome<(Arc<Registry>, Given, Option<LeaveAsker>)> {
    let mut builder = t3dd_command::test_support::test_registry_builder(
        NO_MODULES,
        HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            ..HostFacts::for_tests()
        },
    );
    for (_, declared) in host.declarations() {
        for set in declared.command_sets() {
            builder.add_set(set)?;
        }
    }
    builder.publish(Box::new(host.board()))?;
    let given: Given = Arc::default();
    let mut asker = None;
    if door {
        let posted = Arc::clone(&given);
        let (door, leave) = MainThreadDoor::new(Box::new(move |run| {
            posted.locked().push(run);
            true
        }));
        builder.publish(Box::new(door))?;
        asker = Some(leave);
    }
    Ok((Arc::new(builder.freeze()?), given, asker))
}

/// A host prepared, its loops given, what asks them to leave, its scheduler, and the registry
/// of its commands, whose events a test listens to.
pub(crate) type Listening = (
    ModuleHost,
    Given,
    Option<LeaveAsker>,
    t3dd_tasks::Scheduler,
    Arc<Registry>,
);

/// As `prepared_with`, with the registry of the commands, whose events a test listens to.
pub(crate) fn prepared_listening(
    window: &'static PresentModule,
    door: bool,
    window_on: bool,
) -> Outcome<Listening> {
    let scheduler = test_scheduler(&CpuTopology::given_one_level(TEST_CORES)?)?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(
        &[&P_INPUT, window],
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    )?;
    let (commands, given, asker) = commands_of(&host, door)?;
    let facts = FactSet::new();
    let read = PrepareGiven {
        facts: &facts,
        settings: &[],
        clock,
    };
    let on = move |name: ModuleName| window_on || name != MAIN_THREAD_MODULE;
    test_support::prepare(&mut host, &scheduler, &commands, &read, &on)?;
    Ok((host, given, asker, scheduler, commands))
}

/// Serves `host` until `name` is in `state`, the graphs of each generation put in force as
/// node S3 does: whether it came within `TEST_WAIT_LIMIT`.
pub(crate) fn serve_until(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    name: &str,
    state: ModuleState,
) -> bool {
    until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        let wanted = host.board().wanted_generation();
        host.graphs_in_force(wanted);
        host.serve(
            ctx,
            ServeLent {
                settings: None,
                budget: None,
            },
        );
        host.board().state_of(name) == Some(state)
    })
}

/// The loop the door was given.
pub(crate) fn given_loop(given: &Given) -> Outcome<Box<dyn MainThreadLoop>> {
    Ok(given.locked().pop().ok_or("a loop was given")?)
}

/// Asks the loop to leave by the door's `asker`.
pub(crate) fn ask_leave(asker: Option<LeaveAsker>) -> Outcome {
    let Some(asker) = asker else {
        return Err("the door is published".into());
    };
    asker.ask();
    Ok(())
}

/// The host stopped, then its scheduler.
pub(crate) fn stop(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    scheduler: t3dd_tasks::Scheduler,
) {
    host.stop_all(ctx, ChangeCause::HostStop);
    scheduler.stop();
}
