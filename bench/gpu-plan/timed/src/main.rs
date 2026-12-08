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

mod image;

use bench_runner::{ParamsReader, build_description};
use serde_json::json;
use std::process::ExitCode;

fn run() -> Result<(), String> {
    let given = bench_runner::timed_arguments(std::env::args(), &["--params"])?;
    if given.iter().any(|(k, _)| k == "--describe") {
        println!("{}", build_description());
        return Ok(());
    }
    let text = given
        .iter()
        .find(|(k, _)| k == "--params")
        .map(|(_, v)| v.as_str())
        .ok_or("--params is required")?;
    let params: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("--params: {e}"))?;
    let result = image::run(&ParamsReader(&params))?;
    println!(
        "{}",
        json!({ "compiled": build_description(), "params": params, "result": result })
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("gpu-plan-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
