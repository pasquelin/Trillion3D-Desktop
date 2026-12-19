//! The stage of trial follows the cadence of the output (spec 343, point 2). Started without one,
//! the module of the game adds no stage while the main track plays twice its bound of steps
//! pending; a cadence written adds it, a cadence emptied removes it, and a cadence written again
//! brings it back. Each time, the module is asked only because the copy of `frame.output.*` in
//! the world moved (`demo.take_rules`).

mod cadence_phases;
mod common;

use p1_simulation::world_demo;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::cadence_phases::{Phase, Wanted, assert_played};
use self::common::{Folder, Served, nothing_at_stop, present, run_to_its_stop, started};

/// Fixed (test): the cadence of the output left empty at the start.
const NO_CADENCE: &str = "--set=frame.output.rate_hz=null";

/// Fixed (test): no stage, a cadence, none, another.
const PHASES: [Phase; 4] = [
    (
        Wanted::Holds(false),
        Some(r#"{"name": "frame.output.rate_hz", "value": "60"}"#),
    ),
    (
        Wanted::Drawing,
        Some(r#"{"name": "frame.output.rate_hz", "value": "null"}"#),
    ),
    (
        Wanted::Gone,
        Some(r#"{"name": "frame.output.rate_hz", "value": "90"}"#),
    ),
    (Wanted::Drawing, None),
];

/// The phases, at each service.
fn play(commands: &Registry) {
    cadence_phases::play(commands, &PHASES);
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
    assert_played(&PHASES);
}
