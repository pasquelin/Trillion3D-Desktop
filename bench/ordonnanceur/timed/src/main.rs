//! The measured program of the bench `ordonnanceur`, for one launch of one build. The bench's
//! command (`bench/ordonnanceur/`) owns the settings and their defaults, builds this program
//! twice — against the crate `t3dd_tasks` of the head and against that of the reference — and
//! runs the two builds in turn; launched alone, it is not a measure.
//!
//! ```text
//! ordonnanceur-timed --describe
//! ordonnanceur-timed --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; `--params` plays the paths it names
//! (`fire.rs`) and prints their lots, one JSON object on the standard output. Nothing is
//! written to a file.

mod fire;
mod pump;

use bench_runner::{ParamsReader, build_description};
use serde_json::{Value, json};
use std::process::ExitCode;

fn run() -> Result<(), String> {
    let given = bench_runner::timed_arguments(std::env::args(), &["--params"])?;
    if given.iter().any(|(k, _)| k == "--describe") {
        // The profile of a shipped game unwinds: its cleanup pads are what the measure looks at,
        // and the command checks the panic strategy described.
        println!("{}", build_description());
        return Ok(());
    }
    let text = given
        .iter()
        .find(|(k, _)| k == "--params")
        .map(|(_, v)| v.as_str())
        .ok_or("--params is required")?;
    let params: Value = serde_json::from_str(text).map_err(|e| format!("--params: {e}"))?;
    let result = fire::run(&ParamsReader(&params))?;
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
            eprintln!("ordonnanceur-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
