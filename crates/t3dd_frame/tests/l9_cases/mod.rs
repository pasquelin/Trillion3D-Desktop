//! The cases of the paired tracks and of the tracks that go back.

/// How the commands of the boundary of the tests read a setting of a world.
pub(crate) use crate::l2_common::settings::{as_u32, world_value};
/// What the commands of the boundary of the tests name of the crate.
pub(crate) use t3dd_frame::clock::SimStep;
pub(crate) use t3dd_frame::step::{BoundarySettingsReader, STEP_RESOURCES};

/// The host and the commands of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of the graph of a step, shared whole: this program makes its registry through them, not a settings service"
)]
#[path = "../l3_cases/commands.rs"]
mod commands;
/// The commands of the boundary of the tests, shared whole.
#[expect(
    dead_code,
    reason = "the commands of the boundary of the tests, shared whole: this program reads their world and their reader"
)]
#[path = "../l3b_cases/tally.rs"]
mod tally;
/// The worlds, systems and tracks of the tests of the graph of a step, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of the graph of a step, shared whole: this program adds its own tracks through them"
)]
#[path = "../l3_cases/trial.rs"]
mod trial;

/// The bench of the tests of control, shared whole.
#[expect(
    dead_code,
    reason = "the bench of the tests of control, shared whole: this program pairs its tracks, and replays no script"
)]
#[path = "../l6b_cases/bench.rs"]
mod bench;
/// The commands of the tests that hold an answer or a lot, shared whole.
#[path = "../l6b_cases/holder.rs"]
mod holder;

#[cfg(feature = "rollback")]
mod effects;
mod pair;
#[cfg(feature = "rollback")]
mod resim;
#[cfg(feature = "rollback")]
mod rewind;
