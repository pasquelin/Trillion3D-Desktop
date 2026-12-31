//! An own empty cadence of the stage `main` is no output (spec 343, point 2): with
//! `frame.output.rate_hz@output:main` emptied and the common cadence at the one of the project, the
//! stage leaves and stays away while the main track plays twice its bound of steps pending: it
//! does not come back and go again.

mod cadence_phases;
mod common;

use p1_simulation::world_demo;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::cadence_phases::{Phase, Wanted, assert_played};
use self::common::{Folder, Served, nothing_at_stop, present, run_to_its_stop, started};

/// Fixed (test): the stage drawing, its own cadence emptied, the stage gone and held away.
const PHASES: [Phase; 3] = [
    (
        Wanted::Drawing,
        Some(r#"{"name": "frame.output.rate_hz@output:main", "value": "null"}"#),
    ),
    (Wanted::Gone, None),
    (Wanted::Holds(false), None),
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
fn an_own_empty_cadence_of_main_keeps_the_stage_out() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[]);
    drop(commands);
    run_to_its_stop(engine);
    assert_played(&PHASES);
}
