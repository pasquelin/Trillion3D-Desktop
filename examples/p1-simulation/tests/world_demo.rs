//! The module of the game in the engine of the example (`world_demo`, docs/design/ecs.md
//! amendment 44 point 9): its game action `demo.move` is in the registry of the host, and, once
//! the swarm has its size, no task of its systems allocates. The counting allocator of `t3dd_alloc`
//! is given to the probe of the scheduler once warmed up, the image played on one participant
//! (`task.frame_workers` at 1), as the probe asks; the services of the background are turned off
//! by setting, as the guards of C-2 turn them off. The tasks of the engine are the business of
//! `alloc_frame.rs` and `alloc_per_task.rs`: this program judges the systems of the game. A module
//! of the tests counts the movers of the world at each service, so that the swarm is seen to run:
//! as many movers as the births of a span; then the module of the game is switched off
//! (`module.disable`), and its stop leaves no mover.

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use p1_simulation::world_demo;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, Nanos};
use t3dd_command::Registry;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_module::{
    ModuleDefinition, PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext,
};

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the images run before the probe counts, past the start, the first image and the
/// span of the first movers (`demo.lifespan_steps` as the launch sets it).
const WARM_UP: u32 = 120;

/// Fixed (test): the images the probe counts.
const MEASURED: u32 = 120;

/// Fixed (format): what the name of every task of a system of the game starts with.
const GAME_TASKS: &str = "demo.";

/// Fixed (test): the span of the movers the launch sets (`demo.lifespan_steps`), within the
/// warm-up.
const LIFESPAN_STEPS: usize = 30;

/// Fixed (structure): the instant of a due of service already passed, which makes the host serve
/// the watch at each lot of service of the main track.
const PASSED: Nanos = Nanos(0);

/// Fixed (test): the services the module of the game is given to stop once switched off, before
/// the test gives up on it.
const STOP_WAIT: u32 = 120;

/// The movers of the world at the last service of the watch.
static MOVERS: AtomicUsize = AtomicUsize::new(0);

/// The first refusal the watch met in its count of the movers, if any: the test fails on it,
/// rather than read a count that was never made.
static WATCH_REFUSED: Mutex<Option<String>> = Mutex::new(None);

/// Notes the first refusal of the watch.
fn watch_refused(refused: &t3dd_ecs::EcsError) {
    WATCH_REFUSED
        .locked()
        .get_or_insert_with(|| refused.to_string());
}

/// The movers the watch counted when the module of the game was switched off, then once it
/// stopped (or `STOP_WAIT` services after).
static MOVERS_AT_SWITCH: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// The watch of the swarm: a module of the tests served at each lot, which counts the movers of
/// the world. Its query is made at its first service, before the warm-up ends: a count then
/// allocates nothing.
struct Watch;

impl ModuleDefinition for Watch {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Watching(None)))
    }
}

/// The watch, installed: its query of the movers, once made.
struct Watching(Option<QueryState<&'static world_demo::Lifespan>>);

impl PreparedModule for Watching {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Watching {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if self.0.is_none() {
            match QueryState::new(ctx.world.types()) {
                Ok(state) => self.0 = Some(state),
                Err(refused) => return watch_refused(&refused),
            }
        }
        let Some(state) = self.0.as_mut() else {
            return;
        };
        let mut movers = 0;
        let counted = ctx
            .world
            .query(state, WorldVersion(0))
            .and_then(|mut query| query.for_each_chunk(|view| movers += view.len()));
        match counted {
            Ok(()) => MOVERS.store(movers, Ordering::Relaxed),
            Err(refused) => watch_refused(&refused),
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        Some(PASSED)
    }
}

/// The watch.
static WATCH: Watch = Watch;

/// Its entry.
static WATCH_ENTRY: PresentModule = PresentModule::new(
    ModuleName("watch"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &WATCH,
);

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// What `task.probe.status` answered once every image was counted, then what
/// `command.describe` says of `demo.move`.
static SAID: Mutex<Option<(serde_json::Value, serde_json::Value)>> = Mutex::new(None);

/// At each service: gives the probe the counting allocator once warmed up; once every image is
/// counted, reads what the probe saw, then the description of the game action, and switches the
/// module of the game off (`module.disable`); once the watch counts no mover, or `STOP_WAIT`
/// services after, asks the stop.
fn count(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    let switched = WARM_UP + MEASURED;
    if service == WARM_UP {
        assert!(t3dd_tasks::install_allocation_probe(&COUNTING_ALLOCATOR));
    } else if service == switched {
        let status = answer(commands, "task.probe.status", "{}");
        let described = answer(commands, "command.describe", r#"{"name": "demo.move"}"#);
        *SAID.locked() = status.zip(described);
        *MOVERS_AT_SWITCH.locked() = Some((MOVERS.load(Ordering::Relaxed), usize::MAX));
        let _switching = answer(commands, "module.disable", r#"{"name": "demo"}"#);
    } else if service > switched {
        let left = MOVERS.load(Ordering::Relaxed);
        if left == 0 || service >= switched + STOP_WAIT {
            if let Some((_, after)) = MOVERS_AT_SWITCH.locked().as_mut() {
                *after = left;
            }
            ask_stop(commands);
        }
    }
}

/// The module of the tests, which counts.
static SERVED: Served = Served(count, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The module of the game.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the test: the game's, the watch, then the module of the tests.
static PRESENT: [&PresentModule; 3] = [&GAME, &WATCH_ENTRY, &ENTRY];

#[test]
fn the_systems_of_the_game_allocate_nothing() {
    let folder = Folder::new();
    // A span of the movers within the warm-up: the swarm has its size before the first image
    // counted, each step then ending as many movers as it makes.
    let span = format!("--set=demo.lifespan_steps={LIFESPAN_STEPS}");
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            &span,
            "--set=task.frame_workers=1",
            "--set=memory.pressure.poll_interval_ms=0",
            "--set=task.throttle.probe=off",
        ],
    );
    drop(commands);
    run_to_its_stop(engine);
    let (status, described) = SAID.locked().take().unwrap_or_else(|| {
        panic!("task.probe.status or command.describe was queued, or never called")
    });
    assert_eq!(described["status"], "done", "{described}");
    if let Some(refused) = WATCH_REFUSED.locked().take() {
        panic!("the watch could not count the movers: {refused}");
    }
    let per_step =
        usize::try_from(world_demo::DemoSettings::default().spawn_per_step).unwrap_or(usize::MAX);
    let (at_switch, after_stop) = MOVERS_AT_SWITCH
        .locked()
        .take()
        .unwrap_or_else(|| panic!("the module of the game was never switched off"));
    assert_eq!(
        at_switch,
        per_step * LIFESPAN_STEPS,
        "the swarm ran: the births of a span live"
    );
    assert_eq!(
        after_stop, 0,
        "the stop of the module of the game ends its movers"
    );
    let result = &status["result"];
    assert_eq!(result["counting"], true, "{status}");
    let tasks = result["tasks"].as_array().map_or(&[][..], Vec::as_slice);
    let of_the_game: Vec<&serde_json::Value> = tasks
        .iter()
        .filter(|task| {
            task["task"]
                .as_str()
                .is_some_and(|name| name.starts_with(GAME_TASKS))
        })
        .collect();
    assert!(
        of_the_game.is_empty(),
        "tasks of the game that allocated: {of_the_game:?}"
    );
}
