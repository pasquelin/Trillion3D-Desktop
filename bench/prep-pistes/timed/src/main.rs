//! The timed program of the preparatory bench `prep-pistes`, for one part and one launch. The
//! bench's command (`bench/prep-pistes/`) owns the settings and their defaults, builds this
//! program, and runs it part by part; launched alone, it is not a measure.
//!
//! ```text
//! prep-pistes-timed --describe
//! prep-pistes-timed --part evaluate|roundtrip --params <json> --output <file>|-
//! ```
//!
//! `--describe` prints what the build was compiled for. `--output` receives the result of the
//! part; `-`, the standard output (a build run by a runner that gives it no folder, WebAssembly).

mod curves;
mod eval;
mod evaluate;
mod fields;
mod params;
mod rate_text;
mod roundtrip;

use serde_json::{Value, json};
use std::process::ExitCode;

/// What this build was compiled for.
fn compiled() -> Value {
    // The description every timed program gives, and `simd128`, the extension of the web.
    let mut compiled = bench_runner::build_description();
    compiled["target_features"]["simd128"] = json!(cfg!(target_feature = "simd128"));
    compiled
}

fn run() -> Result<(), String> {
    let launch = bench_runner::TimedLaunch::read(&[
        bench_runner::PART_OPTION,
        bench_runner::PARAMS,
        bench_runner::OUTPUT_OPTION,
    ])?;
    launch.answer(
        &compiled,
        Some(bench_runner::OUTPUT_OPTION),
        &|reader| match launch.text(bench_runner::PART_OPTION)? {
            fields::EVALUATE => evaluate::run(reader),
            fields::ROUNDTRIP => roundtrip::run(reader),
            part => Err(bench_runner::unknown("part", part)),
        },
    )
}

fn main() -> ExitCode {
    bench_runner::program_exit(env!("CARGO_PKG_NAME"), run())
}
