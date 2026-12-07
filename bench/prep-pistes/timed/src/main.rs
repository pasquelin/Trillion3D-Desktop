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
mod timing;

use params::Params;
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
    let given =
        bench_runner::timed_arguments(std::env::args(), &["--part", "--params", "--output"])?;
    let get = |name: &str| {
        given
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .ok_or(format!("{name} is required"))
    };
    if given.iter().any(|(k, _)| k == "--describe") {
        println!("{}", compiled());
        return Ok(());
    }
    let part = get("--part")?;
    let params: Value =
        serde_json::from_str(&get("--params")?).map_err(|e| format!("--params: {e}"))?;
    let reader = Params(&params);
    let result = match part.as_str() {
        "evaluate" => evaluate::run(&reader)?,
        "roundtrip" => roundtrip::run(&reader)?,
        _ => return Err(format!("unknown part '{part}'")),
    };
    let text = json!({ "compiled": compiled(), "params": params, "result": result }).to_string();
    match get("--output")?.as_str() {
        "-" => {
            println!("{text}");
            Ok(())
        }
        path => std::fs::write(path, text).map_err(|e| format!("{path}: {e}")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-pistes-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
