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
    json!({
        "debug_assertions": cfg!(debug_assertions),
        "target_arch": std::env::consts::ARCH,
        // A few extensions of each architecture the engine targets: the command checks that each
        // is on exactly when the level read turns it on, and that one at least is on.
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
            "sse2": cfg!(target_feature = "sse2"),
            "sse4.2": cfg!(target_feature = "sse4.2"),
            "avx2": cfg!(target_feature = "avx2"),
            "fma": cfg!(target_feature = "fma"),
            "avx512f": cfg!(target_feature = "avx512f"),
            "simd128": cfg!(target_feature = "simd128"),
        },
    })
}

fn arguments() -> Result<Vec<(String, String)>, String> {
    let mut args = std::env::args().skip(1);
    let mut given = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => given.push((arg, String::new())),
            "--part" | "--params" | "--output" => {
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
