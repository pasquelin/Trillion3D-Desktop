//! A size of the stage of trial written for the main track alone stays the one of the stage when
//! another setting of `demo.*` changes for all (spec 343, point 22): `settings_changed` gives the
//! stage the common values, then `demo.take_rules` finds that those of the world are others, and asks
//! the service. Fault seen failing: the sizes given by `settings_changed` not noted (the stage keeps
//! the common one).

mod common;

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use p1_simulation::{output_stage, world_demo};
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the services after which the test gives up.
const GIVE_UP_AFTER: u32 = 7_200;

/// Fixed (test): a small swarm, steady after its span: no growth of the box asks the service of
/// the module, so only the change of the sizes may ask it.
const SMALL_SWARM: [&str; 2] = [
    "--set=demo.spawn_per_step=1",
    "--set=demo.lifespan_steps=60",
];

/// Fixed (test): the images drawn before the first write, and after the last: four spans of the
/// swarm.
const STEADY_IMAGES: u64 = 240;

/// Fixed (test): the size of the main track, other than the default.
const OWN: usize = 90;

/// Fixed (test): its writing for the main track alone.
const OWN_WRITE: &str = r#"{"name": "demo.output_ask_at_percent@track:0", "value": "90"}"#;

/// Fixed (test): the change of another setting, for all.
const COMMON_WRITE: &str = r#"{"name": "demo.speed_m_per_s", "value": "3.0"}"#;

/// Fixed (structure): not come yet.
const NOT_YET: u64 = u64::MAX;

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// The writes made so far: the one of the track, then the common one.
static WRITES: AtomicU32 = AtomicU32::new(0);

/// The images shown at the common write.
static COMMON_AT: AtomicU64 = AtomicU64::new(NOT_YET);

/// The size of the stage at the end.
static AT_END: AtomicU64 = AtomicU64::new(NOT_YET);

/// At each service: once the swarm is steady, writes the size of the track; once the stage has it,
/// writes the common setting; `STEADY_IMAGES` later, keeps the size of the stage and asks the stop.
fn play(commands: &Registry) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let Some(stage) = output_stage::last_served() else {
        return;
    };
    let shown = stage.images_shown();
    match WRITES.load(Ordering::Relaxed) {
        0 if shown >= STEADY_IMAGES => {
            WRITES.store(1, Ordering::Relaxed);
            let _answer = answer(commands, "setting.set", OWN_WRITE);
        }
        1 if stage.ask_at_percent() == OWN => {
            WRITES.store(2, Ordering::Relaxed);
            COMMON_AT.store(shown, Ordering::Relaxed);
            let _answer = answer(commands, "setting.set", COMMON_WRITE);
        }
        2 if shown
            >= COMMON_AT
                .load(Ordering::Relaxed)
                .saturating_add(STEADY_IMAGES) =>
        {
            AT_END.store(stage.ask_at_percent() as u64, Ordering::Relaxed);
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

static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn the_size_of_the_track_outlives_a_common_change() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &SMALL_SWARM);
    drop(commands);
    run_to_its_stop(engine);
    assert_eq!(
        WRITES.load(Ordering::Relaxed),
        2,
        "the stage took the size of the track"
    );
    assert_eq!(AT_END.load(Ordering::Relaxed), OWN as u64);
}
