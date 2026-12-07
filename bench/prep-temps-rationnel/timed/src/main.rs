//! The timed program of the preparatory bench `prep-temps-rationnel`, for one part and one
//! launch. The bench's command (`bench/prep-temps-rationnel/`) owns the settings and their
//! defaults, builds this program, and runs it one part at a time; launched alone, it is not a
//! measure.
//!
//! ```text
//! prep-temps-rationnel-timed --describe
//! prep-temps-rationnel-timed --part cost|drift|timecode --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; a part prints its result, one JSON
//! object on the standard output. Nothing is written to a file.

mod cost;
mod drift;
mod forms;
mod params;
mod span;
mod stats;
mod timecode;

use bench_runner::{ParamsReader, build_description};
use serde_json::{Value, json};
use std::process::ExitCode;

fn run() -> Result<(), String> {
    let given = bench_runner::timed_arguments(std::env::args(), &["--part", "--params"])?;
    if given.iter().any(|(k, _)| k == "--describe") {
        println!("{}", build_description());
        return Ok(());
    }
    let get = |name: &str| {
        given
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .ok_or(format!("{name} is required"))
    };
    let params: Value =
        serde_json::from_str(get("--params")?).map_err(|e| format!("--params: {e}"))?;
    let reader = ParamsReader(&params);
    let result = match get("--part")? {
        "cost" => cost::run(&reader)?,
        "drift" => drift::run(&reader)?,
        "timecode" => timecode::run(&reader)?,
        part => return Err(format!("unknown part '{part}'")),
    };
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
            eprintln!("prep-temps-rationnel-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
