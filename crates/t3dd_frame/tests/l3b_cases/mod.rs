//! The cases of lot frame-L3b, by subject.

/// What the commands of the boundary of the tests name of the crate.
pub(crate) use t3dd_frame::clock::SimStep;
pub(crate) use t3dd_frame::step::BoundarySettingsReader;

/// The host and the commands of the tests of frame-L3, shared whole.
#[expect(
    dead_code,
    reason = "the host and the commands of the tests of frame-L3, shared whole: this program uses the host and the entry of a file, not the settings service"
)]
#[path = "../l3_cases/commands.rs"]
mod commands;
/// The worlds, systems and tracks of the tests of frame-L3, shared whole.
#[expect(
    dead_code,
    reason = "the worlds, systems and tracks of the tests of frame-L3, shared whole: this program adds its own tracks through them"
)]
#[path = "../l3_cases/trial.rs"]
mod trial;

mod boundary;
mod passes;
mod service;
mod tally;
