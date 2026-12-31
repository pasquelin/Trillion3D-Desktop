//! The look of the module of the game at the copies of the outputs (`demo.output_look`) is written
//! only when what it follows moves (spec 343, point 22): a change of `demo.*` that asks no other size
//! of the stage moves the copies of the world, `demo.take_rules` looks at them, and the version of
//! the look stays as it was.

mod common;

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use p1_simulation::world_demo::{self, OutputLook};
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, Nanos};
use t3dd_command::Registry;
use t3dd_module::{
    ModuleDefinition, PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext,
};

use self::common::{
    Folder, PASSED, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the services after which the test gives up.
const GIVE_UP_AFTER: u32 = 7_200;

/// Fixed (test): the steps played after the change of `demo.*` before the look is compared.
const STEPS_AFTER: u64 = 240;

/// Fixed (test): the change of `demo.*`, another speed of the movers born.
const SPEED: &str = r#"{"name": "demo.speed_m_per_s", "value": "3.0"}"#;

/// Fixed (structure): no version read yet.
const UNREAD: u64 = u64::MAX;

/// The version of the last write of the look, as the watch read it at its last service.
static LOOK_VERSION: AtomicU64 = AtomicU64::new(UNREAD);

/// The steps played by the main track, as the watch read them.
static STEPS: AtomicU64 = AtomicU64::new(0);

/// The version of the look when the change was asked, and the steps then.
static BEFORE: AtomicU64 = AtomicU64::new(UNREAD);

/// The steps when the change was asked.
static ASKED_AT: AtomicU64 = AtomicU64::new(UNREAD);

/// The version of the look at the end.
static AFTER: AtomicU64 = AtomicU64::new(UNREAD);

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// The watch: a module of the tests served at each lot, which reads the version of the look.
struct Watch;

impl ModuleDefinition for Watch {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Watching))
    }
}

/// The watch, installed.
struct Watching;

impl PreparedModule for Watching {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Watching {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if let Some(key) = ctx.world.types().resources().key_of::<OutputLook>() {
            LOOK_VERSION.store(ctx.world.resource_version(key).0, Ordering::Relaxed);
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        Some(PASSED)
    }
}

static WATCH: Watch = Watch;

static WATCH_ENTRY: PresentModule = PresentModule::new(
    ModuleName("watch"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &WATCH,
);

/// The steps played by the main track, as `frame.status` says them.
fn steps_played(commands: &Registry) -> Option<u64> {
    let status = answer(commands, "frame.status", "{}")?;
    status["result"]["tracks"][0]["steps_played"]
        .as_str()?
        .parse()
        .ok()
}

/// At each service: once the look was read, asks the change; then, `STEPS_AFTER` steps on,
/// keeps the version of the look and asks the stop.
fn play(commands: &Registry) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let Some(played) = steps_played(commands) else {
        return;
    };
    STEPS.store(played, Ordering::Relaxed);
    let look = LOOK_VERSION.load(Ordering::Relaxed);
    if look == UNREAD || AFTER.load(Ordering::Relaxed) != UNREAD {
        return;
    }
    match ASKED_AT.load(Ordering::Relaxed) {
        UNREAD => {
            BEFORE.store(look, Ordering::Relaxed);
            ASKED_AT.store(played, Ordering::Relaxed);
            let _answer = answer(commands, "setting.set", SPEED);
        }
        asked if played >= asked.saturating_add(STEPS_AFTER) => {
            AFTER.store(look, Ordering::Relaxed);
            ask_stop(commands);
        }
        _ => {}
    }
}

static SERVED: Served = Served(play, nothing_at_stop);

static ENTRY: PresentModule = present(&SERVED);

static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

static PRESENT: [&PresentModule; 3] = [&GAME, &WATCH_ENTRY, &ENTRY];

#[test]
fn the_look_is_written_only_when_its_versions_move() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[]);
    drop(commands);
    run_to_its_stop(engine);
    let (before, after) = (
        BEFORE.load(Ordering::Relaxed),
        AFTER.load(Ordering::Relaxed),
    );
    assert_ne!(after, UNREAD, "the run reached its end");
    assert_eq!(
        before, after,
        "a change of demo.* leaves the look unwritten"
    );
}
