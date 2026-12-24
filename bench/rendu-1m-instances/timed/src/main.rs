//! The measured program of the bench `rendu-1m-instances`, one launch per case and per run. The
//! bench's command (`bench/rendu-1m-instances/`) owns the settings and their defaults, builds this
//! program with the key of the machine in `T3DD_GPU_SHADER_TRUST_KEY`, writes the project it opens,
//! and runs it; launched alone, it is not a measure.
//!
//! ```text
//! rendu-1m-instances-timed --describe
//! rendu-1m-instances-timed --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; a launch prints its result, one JSON object
//! on the standard output. The engine is that of a shipped game, started by its facade with the
//! modules a drawn scene needs and `bench_scene` (`game.rs`); no window is opened.

mod fields;
mod game;
mod images;
// The output no window shows is written once, in the example of the first scene.
#[path = "../../../../examples/p3-premiere-scene/src/offscreen.rs"]
mod offscreen;
mod scene;

use std::process::ExitCode;

use game::MODULE_NAME;

t3dd_alloc::install_engine_allocator!(auto);

fn main() -> ExitCode {
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(&[bench_runner::PARAMS], &|_, reader| {
            game::run(reader, ENGINE_ALLOCATOR)
        }),
    )
}
