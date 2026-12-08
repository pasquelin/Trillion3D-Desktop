//! The measured program of the bench `gpu-encodage-copies`, for one launch of one build. The
//! bench's command (`bench/gpu-encodage-copies/`) owns the settings and their defaults, builds this
//! program twice — against the crates `t3dd_gpu`, `t3dd_gpu_metal` and `t3dd_metal_bridge` of the
//! head and against those of the reference — and runs the two builds in turn; launched alone, it
//! is not a measure.
//!
//! ```text
//! gpu-encodage-copies-timed --describe
//! gpu-encodage-copies-timed --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; `--params` plays the shapes it names — the
//! encoding of copies on Metal (`encode.rs`), then a turn of a surface on a window (`surface.rs`),
//! on the main thread — and prints their lots, one JSON object on the standard output. Nothing is
//! written to a file. Off the systems of Apple, it measures nothing and says so.

#[cfg(target_os = "macos")]
mod device;
#[cfg(target_os = "macos")]
mod encode;
// Read on the systems of Apple alone, where the shapes are played; its tests run everywhere.
#[cfg(any(target_os = "macos", test))]
mod setup;
#[cfg(target_os = "macos")]
mod surface;

use bench_runner::{ParamsReader, build_description};
use serde_json::{Value, json};
use std::process::ExitCode;

/// Plays every shape `params` names, the encoding shapes first, then the surface, which keeps the
/// main thread to its end; then reads the step of the clock once, outside any lot: each path's
/// resolution (`resolution_ns`), the finest one reading of its time is read to.
#[cfg(target_os = "macos")]
fn measure(params: &ParamsReader) -> Result<Value, String> {
    use setup::{Setup, Shape};

    let setup = &Setup::read(params)?;
    let topology = timed_gpu::machine()?;
    let mut paths = Vec::new();
    for &shape in &setup.shapes {
        paths.push(match shape {
            Shape::Buffer | Shape::Rows => encode::play(shape, setup, &topology)?,
            Shape::Surface => surface::play(setup)?,
        });
    }
    let step = bench_runner::clock_step_ns(setup.clock_step_changes)
        .ok_or("the step of the clock was not read: no change asked")?;
    for path in &mut paths {
        path["resolution_ns"] = json!(step);
    }
    Ok(json!({ "paths": paths, "clock_step_ns": step }))
}

/// Off the systems of Apple: the realization measured does not exist there.
#[cfg(not(target_os = "macos"))]
fn measure(_: &ParamsReader) -> Result<Value, String> {
    Err(
        "the realization of Metal exists on the systems of Apple alone: nothing is measured on \
         this system"
            .to_owned(),
    )
}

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
    let params: Value = serde_json::from_str(text).map_err(|e| format!("--params: {e}"))?;
    let result = measure(&ParamsReader(&params))?;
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
            eprintln!("gpu-encodage-copies-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
