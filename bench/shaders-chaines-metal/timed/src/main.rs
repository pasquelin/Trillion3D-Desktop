//! The measured program of the bench `shaders-chaines-metal`, one launch for every way. The
//! bench's command (`bench/shaders-chaines-metal/`) owns the settings and their defaults, builds
//! this program with the key of the machine in `T3DD_GPU_SHADER_TRUST_KEY`, and runs it; launched
//! alone, it is not a measure.
//!
//! ```text
//! shaders-chaines-metal-timed --describe
//! shaders-chaines-metal-timed --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; a launch prints its result, one JSON
//! object on the standard output.

#[cfg(target_os = "macos")]
mod card;
#[cfg(target_os = "macos")]
mod chains;
#[cfg(target_os = "macos")]
mod fields;
#[cfg(target_os = "macos")]
mod measure;

use std::process::ExitCode;

#[cfg(target_os = "macos")]
use measure::run;

/// Nothing is measured without Metal and its compilers.
#[cfg(not(target_os = "macos"))]
fn run(_reader: &bench_runner::ParamsReader<'_>) -> Result<serde_json::Value, String> {
    Err("Metal and its compilers exist on a Mac alone: nothing is measured here".to_owned())
}

fn main() -> ExitCode {
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(&[bench_runner::PARAMS], &|_, reader| run(reader)),
    )
}
