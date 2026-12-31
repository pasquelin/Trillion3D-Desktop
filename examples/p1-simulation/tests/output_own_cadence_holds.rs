//! The cadence of the stage `main` of its own beats the common one (spec 343, point 2): with
//! `frame.output.rate_hz@output:main` at 120, a common cadence emptied leaves the stage in place,
//! drawing, while the main track plays twice its bound of steps pending; its own cadence emptied
//! then, the stage leaves.

mod cadence_phases;
mod common;

use p1_simulation::world_demo;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::cadence_phases::{Phase, Wanted, assert_played};
use self::common::{Folder, Served, nothing_at_stop, present, run_to_its_stop, started};

/// Fixed (test): the stage drawing, its own cadence, the common one emptied, the stage held, then
/// its own cadence emptied too: the stage leaves.
const PHASES: [Phase; 4] = [
    (
        Wanted::Drawing,
        Some(r#"{"name": "frame.output.rate_hz@output:main", "value": "120"}"#),
    ),
    (
        Wanted::Holds(true),
        Some(r#"{"name": "frame.output.rate_hz", "value": "null"}"#),
    ),
    (
        Wanted::Holds(true),
        Some(r#"{"name": "frame.output.rate_hz@output:main", "value": "null"}"#),
    ),
    (Wanted::Gone, None),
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
fn an_own_cadence_of_main_holds_the_stage_without_a_common_one() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[]);
    drop(commands);
    run_to_its_stop(engine);
    assert_played(&PHASES);
}
