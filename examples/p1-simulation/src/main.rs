//! A game without a window: the facade starts the host with the modules of the generated list,
//! runs its conductor and its main track on the main thread until a stop is asked
//! (`engine.stop`), then stops it in order. In a build for development the module `link` lets a
//! terminal drive it by commands (`t3dd`); the output "production" has no such door. What the
//! program says goes to the standard error.

mod engine_modules;
mod scene_demo;

use std::process::ExitCode;

// The module of the game, in the library of the example: the generated list names it at
// `crate::world_demo::MODULE`.
use p1_simulation::world_demo;
use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::EngineBuilder;

/// The launch profile of a build for development.
#[cfg(feature = "t3dd-development")]
const LAUNCH_PROFILE: HostProfile = HostProfile::Development;

/// The launch profile of a shipped game, in the outputs "test" and "production".
#[cfg(not(feature = "t3dd-development"))]
const LAUNCH_PROFILE: HostProfile = HostProfile::ShippedGame;

fn main() -> ExitCode {
    let builder = EngineBuilder::new(HostKind::Game, LAUNCH_PROFILE)
        .modules(
            engine_modules::PRESENT,
            engine_modules::DIRECTORY,
            engine_modules::MARK,
        )
        .allocator(engine_modules::ENGINE_ALLOCATOR);
    // What the demonstrations of the example add before the start; the output stage of trial is
    // served by the module of the game, once it runs.
    scene_demo::enter(builder).run_to_exit()
}
