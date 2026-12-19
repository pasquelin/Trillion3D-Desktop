//! The stage of trial follows the cadence of the output (spec 343, point 2): started without one,
//! the module of the game adds no stage; a cadence written adds it, a cadence emptied removes it,
//! and a cadence written again brings it back. Each time, the module is asked only because the
//! copy of `frame.output.*` in the world moved (`demo.take_rules`).

mod common;

use std::sync::atomic::{AtomicU32, Ordering};

use p1_simulation::world_demo;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the services after which the test gives up.
const GIVE_UP_AFTER: u32 = 7_200;

/// Fixed (test): the cadence of the output left empty at the start.
const NO_CADENCE: &str = "--set=frame.output.rate_hz=null";

/// Fixed (test): what each phase writes once its stage is as wanted: a cadence, none, another.
const WRITES: [&str; 3] = [
    r#"{"name": "frame.output.rate_hz", "value": "60"}"#,
    r#"{"name": "frame.output.rate_hz", "value": "null"}"#,
    r#"{"name": "frame.output.rate_hz", "value": "90"}"#,
];

/// The phases passed: 0 no stage at the start, 1 the stage drew, 2 it left, 3 it drew again.
static PHASE: AtomicU32 = AtomicU32::new(0);

/// Fixed (test): the phase after the last, where the stop is asked.
const LAST_PHASE: u32 = 4;

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// The images of the stage `main`, as `frame.status` says them; `None` without a stage.
fn main_images(commands: &Registry) -> Option<Option<u64>> {
    let status = answer(commands, "frame.status", "{}")?;
    let outputs = status["result"]["outputs"].as_array()?;
    Some(
        outputs
            .iter()
            .find(|output| output["name"] == "main")
            .and_then(|output| output["images"].as_str()?.parse().ok()),
    )
}

/// At each service: once the stage is as the phase wants, writes the next cadence.
fn play(commands: &Registry) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let Some(images) = main_images(commands) else {
        return;
    };
    let phase = PHASE.load(Ordering::Relaxed);
    if phase == LAST_PHASE {
        // The stop is asked: the services before it change nothing.
        return;
    }
    let reached = match phase {
        0 | 2 => images.is_none(),
        _ => images.is_some_and(|images| images > 0),
    };
    if !reached {
        return;
    }
    PHASE.store(phase + 1, Ordering::Relaxed);
    match WRITES.get(usize::try_from(phase).unwrap_or(usize::MAX)) {
        // Played at the next boundary: the answer is not waited for.
        Some(write) => {
            let _answer = answer(commands, "setting.set", write);
        }
        None => ask_stop(commands),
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
fn the_stage_comes_back_with_its_cadence() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[NO_CADENCE]);
    drop(commands);
    run_to_its_stop(engine);
    assert_eq!(
        PHASE.load(Ordering::Relaxed),
        LAST_PHASE,
        "no stage, then a stage, none, and a stage again"
    );
}
