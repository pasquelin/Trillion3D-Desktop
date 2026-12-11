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
mod params;
mod roundtrip;

use bench_runner::ParamsReader;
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
    let launch = bench_runner::TimedLaunch::read(&["--part", "--params", "--output"])?;
    if launch.describes() {
        println!("{}", compiled());
        return Ok(());
    }
    let part = launch.text("--part")?;
    let params = launch.params()?;
    let reader = ParamsReader::new(&params);
    let result = match part {
        "evaluate" => evaluate::run(&reader)?,
        "roundtrip" => roundtrip::run(&reader)?,
        _ => return Err(format!("unknown part '{part}'")),
    };
    launch.write(
        "--output",
        &bench_runner::launch_result(compiled(), params, result),
    )
}

fn main() -> ExitCode {
    bench_runner::program_exit("prep-pistes-timed", run())
}
