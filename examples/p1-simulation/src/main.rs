//! A game without a window: the facade starts the host with the modules of the generated list,
//! runs its conductor and its main track on the main thread until a stop is asked
//! (`engine.stop`), then stops it in order. In a build for development the module `link` lets a
//! terminal drive it by commands (`t3dd`); the output "production" has no such door. What the
//! program says goes to the standard error.

mod engine_modules;
mod output_stage;
mod scene_demo;
mod world_demo;

use std::process::ExitCode;

use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::{EngineBuilder, error_text};

/// The launch profile of a build for development.
#[cfg(feature = "t3dd-development")]
const LAUNCH_PROFILE: HostProfile = HostProfile::Development;

/// The launch profile of a shipped game, in the outputs "test" and "production".
#[cfg(not(feature = "t3dd-development"))]
const LAUNCH_PROFILE: HostProfile = HostProfile::ShippedGame;

fn main() -> ExitCode {
    let builder = EngineBuilder::new(HostKind::Game, LAUNCH_PROFILE).modules(
        engine_modules::PRESENT,
        engine_modules::DIRECTORY,
        engine_modules::MARK,
    );
    // What the demonstrations of the example add before the start.
    let builder = output_stage::enter(scene_demo::enter(world_demo::enter(builder)));
    let mut engine = match builder.start() {
        Ok(engine) => engine,
        Err(refused) => {
            eprintln!("{}", error_text(&refused));
            return ExitCode::FAILURE;
        }
    };
    if let Err(failed) = engine.run() {
        eprintln!("{}", error_text(&failed));
        let _report = engine.stop();
        return ExitCode::FAILURE;
    }
    engine.stop().exit_code()
}
