//! The stage of trial follows `frame.interpolation.snap_distance_m` when it changes (spec 343,
//! precision 22 (b)): the module of the game is asked when the version of the copy of
//! `frame.interpolation.*` in the world moves (`demo.take_rules`), and the root applies the new
//! distance at its next image.

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use p1_simulation::{output_stage, world_demo};
use t3dd_base::test_support::TestFolder;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the services after which the test gives up.
const GIVE_UP_AFTER: u32 = 7_200;

/// Fixed (test): the distance written in the project, in metres.
const SNAP_M: f64 = 2.5;

/// Fixed (test): its writing in the project.
const WRITE: &str = r#"{"name": "frame.interpolation.snap_distance_m", "value": "2.5"}"#;

/// Fixed (format): the folder of the settings of a project, and its file.
const SETTINGS_FILE: [&str; 2] = ["settings", "project.toml"];

/// Fixed (format): the argument that names the project; the last given wins.
const PROJECT_FLAG: &str = "--project";

/// A copy of the settings of the project of the example in `folder`: the project the test writes,
/// the file of the example left as it is.
fn project_copy(folder: &Path) {
    let [settings, file] = SETTINGS_FILE;
    if let Err(error) = std::fs::create_dir_all(folder.join(settings)) {
        panic!("the folder of the settings is made: {error}");
    }
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(settings)
        .join(file);
    if let Err(error) = std::fs::copy(&from, folder.join(settings).join(file)) {
        panic!(
            "the settings of the project {} are copied: {error}",
            from.display()
        );
    }
}

/// Fixed (test): a small swarm, steady after its span: no growth of the box asks the service of
/// the module, so only the change of the copy may ask it.
const SMALL_SWARM: [&str; 2] = [
    "--set=demo.spawn_per_step=1",
    "--set=demo.lifespan_steps=60",
];

/// Fixed (test): the images drawn before the distance is written: four spans of the swarm.
const STEADY_IMAGES: u64 = 240;

/// Whether the distance was written.
static WRITTEN: AtomicBool = AtomicBool::new(false);

/// Whether the stage applied it.
static APPLIED: AtomicBool = AtomicBool::new(false);

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// At each service: once the swarm is steady, writes the distance; then waits for the stage to apply
/// it, and asks the stop.
fn play(commands: &Registry) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let Some(shared) = output_stage::last_served() else {
        return;
    };
    if shared.images_shown() < STEADY_IMAGES {
        return;
    }
    if !WRITTEN.swap(true, Ordering::Relaxed) {
        let _answer = answer(commands, "setting.project.set", WRITE);
        return;
    }
    if shared.snap_distance_m().to_bits() == SNAP_M.to_bits() {
        APPLIED.store(true, Ordering::Relaxed);
        ask_stop(commands);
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

static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn the_stage_applies_a_new_snap_distance() {
    let folder = Folder::new();
    let project = TestFolder::new("t3dd-p1-simulation-project");
    project_copy(project.path());
    let path = project.path().display().to_string();
    let [spawn, lifespan] = SMALL_SWARM;
    let (engine, commands) = started(&folder, &PRESENT, &[PROJECT_FLAG, &path, spawn, lifespan]);
    drop(commands);
    run_to_its_stop(engine);
    assert!(WRITTEN.load(Ordering::Relaxed), "the distance was written");
    assert!(
        APPLIED.load(Ordering::Relaxed),
        "the stage applied the distance written"
    );
}
