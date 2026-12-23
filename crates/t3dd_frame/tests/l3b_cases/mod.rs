//! The cases of the boundary in the step, by subject.

/// How the commands of the boundary of the tests read a setting of a world.
pub(crate) use crate::l2_common::settings::{as_u32, world_value};
/// What the commands of the boundary of the tests name of the crate.
pub(crate) use t3dd_frame::clock::SimStep;
pub(crate) use t3dd_frame::step::{BoundarySettingsReader, STEP_RESOURCES};

/// The host and the commands of the tests of the graph of a step, shared whole.
#[path = "../l3_cases/commands.rs"]
mod commands;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own tracks through them"
)]
#[path = "../l3_cases/trial.rs"]
mod trial;

mod birth;
mod boundary;
mod clock;
mod clock_mode;
mod delay_window;
mod foundation;
mod global;
mod history_reload;
mod home_settings;
mod inputs;
mod passes;
mod phase_master;
mod propagation_passes;
mod run_stop;
mod service;
mod service_nodes;
mod tally;
mod tracks_limit;

/// The steps a track of nothing plays before it falls asleep, at most: it falls asleep at the
/// first step that writes nothing, this is only the margin of the tests.
pub(crate) const STEPS_TO_SLEEP: u64 = 8;
