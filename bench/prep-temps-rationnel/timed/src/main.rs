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

use params::Reader;
use serde_json::{Value, json};
use std::process::ExitCode;

/// What this build was compiled for.
fn compiled() -> Value {
    json!({
        "debug_assertions": cfg!(debug_assertions),
        "target_arch": std::env::consts::ARCH,
        // A few extensions of each architecture the engine targets: the command checks that
        // each is on exactly when the level read turns it on, and that one at least is on.
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
            "sse2": cfg!(target_feature = "sse2"),
            "sse4.2": cfg!(target_feature = "sse4.2"),
            "avx2": cfg!(target_feature = "avx2"),
            "fma": cfg!(target_feature = "fma"),
            "avx512f": cfg!(target_feature = "avx512f"),
        },
    })
}

/// The arguments, each with its value (`--describe` has none).
fn arguments() -> Result<Vec<(String, String)>, String> {
    let mut args = std::env::args().skip(1);
    let mut given = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => given.push((arg, String::new())),
            "--part" | "--params" => {
                let value = args.next().ok_or(format!("{arg} needs a value"))?;
                given.push((arg, value));
            }
            _ => {
                return Err(format!(
                    "unknown argument '{arg}'; see the head of src/main.rs"
                ));
            }
        }
    }
    Ok(given)
}

fn run() -> Result<(), String> {
    let given = arguments()?;
    if given.iter().any(|(k, _)| k == "--describe") {
        println!("{}", compiled());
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
    let reader = Reader(&params);
    let result = match get("--part")? {
        "cost" => cost::run(&reader)?,
        "drift" => drift::run(&reader)?,
        "timecode" => timecode::run(&reader)?,
        part => return Err(format!("unknown part '{part}'")),
    };
    println!(
        "{}",
        json!({ "compiled": compiled(), "params": params, "result": result })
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
