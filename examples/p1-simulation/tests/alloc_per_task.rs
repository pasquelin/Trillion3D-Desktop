//! Criterion C-2, task by task (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/017-core-plan-de-tests-et-de-mesures.md` §12): once warmed up, no task of an image of
//! the example allocates, its world playing the module of the game, `demo`, whose swarm is born and
//! ends at every step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 71). The counting allocator of `t3dd_alloc`
//! is the global allocator of this program, given to the probe of the scheduler once warmed up; the
//! probe reads the count of the whole process, not of one thread, around each task and names a task
//! whose count moved (`task.probe.status`). The image is played on one participant, as the probe
//! asks: one worker of the frame (`task.frame_workers` at 1), the conductor posting the image and
//! sleeping until it ends. Other threads still run beside it — the worker of the service, whose
//! tasks are probed too and named if they allocate, and the thread of the timekeeper, which fires
//! the timers due — and an allocation of theirs during a task of the image is counted for that
//! task: a task named is an allocation of the engine during it, not always its own. The services of
//! the background, out of every task, are turned off by setting for this test only, as the global
//! guard turns them off: the reading of the pressure, and the probe of the throttling, whose
//! verdicts change a fact the registry publishes.

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use p1_simulation::world_demo;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the images run before the probe counts, past the start and the first image.
const WARM_UP: u32 = 120;

/// Fixed (test): the images the probe counts.
const MEASURED: u32 = 120;

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// What `task.probe.status` answered once every image was counted.
static STATUS: Mutex<Option<serde_json::Value>> = Mutex::new(None);

/// At each service: gives the probe the counting allocator once warmed up; once every image is
/// counted, reads what the probe saw — before this service allocates for its call, which the
/// probe counts once the task of the service ends — and asks the stop.
fn count(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    if service == WARM_UP {
        assert!(t3dd_tasks::install_allocation_probe(&COUNTING_ALLOCATOR));
    } else if service == WARM_UP + MEASURED {
        let status = answer(commands, "task.probe.status", "{}");
        *STATUS.locked() = status;
        ask_stop(commands);
    }
}

/// The module of the tests, which counts.
static SERVED: Served = Served(count, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The module of the game: births and ends at every step, what C-2 asks of the world.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the test: the game's, then the module of the tests.
static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn no_task_of_an_image_allocates() {
    let folder = Folder::new();
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            // A span of the movers within the warm-up: the swarm has its size before the first
            // image measured, each step then ending as many movers as it makes.
            "--set=demo.lifespan_steps=30",
            "--set=task.frame_workers=1",
            "--set=memory.pressure.poll_interval_ms=0",
            "--set=task.throttle.probe=off",
        ],
    );
    drop(commands);
    run_to_its_stop(engine);
    let status = STATUS.locked().take().unwrap_or_else(|| {
        panic!("task.probe.status was queued, or never called: it must answer at once")
    });
    let result = &status["result"];
    assert_eq!(result["counting"], true, "{status}");
    assert_eq!(
        result["tasks"].as_array().map(Vec::len),
        Some(0),
        "tasks that allocated: {status}"
    );
}
