//! The measured program of the bench `gpu-plan`, for one launch of one build. The bench's command
//! (`bench/gpu-plan/`) owns the settings and their defaults, builds this program twice — against
//! the crate `t3dd_gpu` of the head and against that of the reference — and runs the two builds in
//! turn; launched alone, it is not a measure.
//!
//! ```text
//! gpu-plan-timed --describe
//! gpu-plan-timed --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; `--params` plays the shapes of an image it
//! names (`image.rs`), times the plan, the parts and the submission of each image (the latter with
//! the execution of the reference backend), and prints their lots, one JSON object on the standard
//! output. Nothing is
//! written to a file.

mod fields;
mod image;

use std::process::ExitCode;

fn main() -> ExitCode {
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(&[bench_runner::PARAMS], &|_, params| image::run(params)),
    )
}
