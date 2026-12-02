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
mod params;
mod pump;

use params::Reader;
use serde_json::{Value, json};
use std::process::ExitCode;

/// What this build was compiled for.
fn compiled() -> Value {
    json!({
        "debug_assertions": cfg!(debug_assertions),
        // The profile of a shipped game unwinds: its cleanup pads are what the measure looks at.
        "panic": if cfg!(panic = "unwind") { "unwind" } else { "abort" },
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
            "--params" => {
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
    let text = given
        .iter()
        .find(|(k, _)| k == "--params")
        .map(|(_, v)| v.as_str())
        .ok_or("--params is required")?;
    let params: Value = serde_json::from_str(text).map_err(|e| format!("--params: {e}"))?;
    let result = fire::run(&Reader(&params))?;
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
            eprintln!("ordonnanceur-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
