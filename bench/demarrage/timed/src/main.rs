//! The measured program of the bench `demarrage`, one launch per case and per run. The bench's
//! command (`bench/demarrage/`) owns the settings and their defaults, builds this program and runs
//! it; launched alone, it is not a measure.
//!
//! ```text
//! demarrage-timed --describe
//! demarrage-timed --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; a launch prints its result, one JSON object
//! on the standard output.

mod fields;
mod game;
mod stopwatch;

use std::process::ExitCode;
use std::time::Instant;

t3dd_alloc::install_engine_allocator!(auto);

fn main() -> ExitCode {
    let entered = Instant::now();
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(&[bench_runner::PARAMS], &|_, reader| match reader
            .text(fields::PART)?
        {
            fields::START => game::run(reader, entered, ENGINE_ALLOCATOR),
            fields::STOPWATCH => stopwatch::run(reader),
            other => Err(format!("{other} is no part of this program")),
        }),
    )
}
