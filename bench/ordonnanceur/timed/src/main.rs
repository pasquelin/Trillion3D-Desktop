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
//! `--describe` prints what the build was compiled for; `--params` plays the part it names
//! (`program_part`: `fire`, `bound`, `grain`, `steal` or `retake`, each in its own file; `part`
//! is the bench's name of the part, which may differ: `task-end` plays `retake`) and the paths of
//! that part it names, and prints their lots, one JSON object on the standard output. Nothing is
//! written to a file.

mod bound;
mod common;
mod fire;
mod grain;
mod pump;
mod retake;
mod steal;

use bench_runner::{ParamsReader, build_description};
use serde_json::{Value, json};
use std::process::ExitCode;

/// The part `part` played with `params`.
fn play(part: &str, params: &ParamsReader) -> Result<Value, String> {
    match part {
        "fire" => fire::run(params),
        "bound" => bound::run(params),
        "grain" => grain::run(params),
        "steal" => steal::run(params),
        "retake" => retake::run(params),
        other => Err(format!("unknown part '{other}'")),
    }
}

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
    let reader = ParamsReader(&params);
    let result = play(&reader.text("program_part")?, &reader)?;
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

/// The tests that play a path take turns: the counters of the tasks are one for the process, and
/// two schedulers at once would share the machine.
#[cfg(test)]
pub fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_part_is_refused() {
        let params = json!({});
        assert!(play("tir", &ParamsReader(&params)).is_err());
    }
}
