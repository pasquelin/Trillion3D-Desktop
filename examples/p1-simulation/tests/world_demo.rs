//! The module of the game in the engine of the example (`world_demo`, docs/design/ecs.md
//! amendment 44 point 9): its game action `demo.move` is in the registry of the host, and, once
//! the swarm has its size, no task of its systems allocates. The counting allocator of `t3dd_alloc`
//! is given to the probe of the scheduler once warmed up, the image played on one participant
//! (`task.frame_workers` at 1), as the probe asks; the services of the background are turned off
//! by setting, as the guards of C-2 turn them off. The tasks of the engine are the business of
//! `alloc_frame.rs` and `alloc_per_task.rs`: this program judges the systems of the game.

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

/// Fixed (test): the images run before the probe counts, past the start, the first image and the
/// span of the first movers (`demo.lifespan_steps` as the launch sets it).
const WARM_UP: u32 = 120;

/// Fixed (test): the images the probe counts.
const MEASURED: u32 = 120;

/// Fixed (format): what the name of every task of a system of the game starts with.
const GAME_TASKS: &str = "demo.";

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// What `task.probe.status` answered once every image was counted, then what
/// `command.describe` says of `demo.move`.
static SAID: Mutex<Option<(serde_json::Value, serde_json::Value)>> = Mutex::new(None);

/// At each service: gives the probe the counting allocator once warmed up; once every image is
/// counted, reads what the probe saw, then the description of the game action, and asks the
/// stop.
fn count(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    if service == WARM_UP {
        assert!(t3dd_tasks::install_allocation_probe(&COUNTING_ALLOCATOR));
    } else if service == WARM_UP + MEASURED {
        let status = answer(commands, "task.probe.status", "{}");
        let described = answer(commands, "command.describe", r#"{"name": "demo.move"}"#);
        *SAID.locked() = status.zip(described);
        ask_stop(commands);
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

/// The modules of the engine of the test: the game's, then the module of the tests.
static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn the_systems_of_the_game_allocate_nothing() {
    let folder = Folder::new();
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            // A span of the movers within the warm-up: the swarm has its size before the first
            // image counted, each step then ending as many movers as it makes.
            "--set=demo.lifespan_steps=30",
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
