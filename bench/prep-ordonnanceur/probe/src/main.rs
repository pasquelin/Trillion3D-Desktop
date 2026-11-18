//! The measured program of the preparatory bench `prep-ordonnanceur` (README.md of the bench):
//! third-party libraries and platform calls reached through them, no logic of the engine.
//!
//! ```text
//! prep-ordonnanceur-probe --describe
//! prep-ordonnanceur-probe <part> --output <file> [--<setting> <value>]...
//! ```
//!
//! Parts: `placement` (A, A5 and the A of E2), `wake` (B1 to B3 and the bursts), `calibrate`
//! (B4, one start), `burn` (the load of B4 on a busy machine), `queues` (C1 to C3), `stealing`
//! (C4 and C5, one load a launch), `pools` (D and D2nd), `topology` (E), `energy` (the energy
//! state, read before a run). Each setting is given by
//! the bench's command, which holds their defaults; one missing or not understood stops the
//! program, as does one given and not read.
//!
//! The whole process counts its allocations (`stats_alloc`): every count is of the process,
//! all its threads together.

mod args;
mod count;
mod order;
mod participants;
mod placement;
mod platform;
mod pools;
mod queues;
mod stats;
mod stealing;
mod throttle;
mod topology;
mod wake;

use serde_json::{Value, json};
use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};
use std::process::ExitCode;

/// Every allocation of the process passes here and is counted.
#[global_allocator]
static GLOBAL: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;

fn main() -> ExitCode {
    stats::start_clock();
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("prep-ordonnanceur-probe: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[String]) -> Result<(), String> {
    if words.first().map(String::as_str) == Some("--describe") {
        println!("{}", describe());
        return Ok(());
    }
    let (part, mut args) = args::Args::parse(words)?;
    let output = args.text("output")?;
    let result = match part.as_str() {
        "placement" => placement::run(&mut args)?,
        "wake" => wake::run(&mut args)?,
        "calibrate" => wake::calibrate(&mut args)?,
        "burn" => wake::burn(&mut args)?,
        "queues" => queues::run(&mut args)?,
        "stealing" => stealing::run(&mut args)?,
        "throttle" => throttle::run(&mut args)?,
        "pools" => pools::run(&mut args)?,
        "topology" => topology::run(&mut args)?,
        "energy" => platform::energy(),
        other => return Err(format!("unknown part '{other}'")),
    };
    args.finish()?;
    let text = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    std::fs::write(&output, text + "\n").map_err(|e| format!("{output}: {e}"))
}

/// What this build was compiled for: the bench's command checks it before measuring.
fn describe() -> Value {
    json!({
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
        "debug_assertions": cfg!(debug_assertions),
    })
}
