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
mod fields;
mod fire;
mod grain;
mod pump;
mod retake;
mod steal;

use bench_runner::ParamsReader;
use serde_json::Value;
use std::process::ExitCode;

/// The part `part` played with `params`.
fn play(part: &str, params: &ParamsReader) -> Result<Value, String> {
    match part {
        fields::FIRE => fire::run(params),
        fields::BOUND => bound::run(params),
        fields::GRAIN => grain::run(params),
        fields::STEAL => steal::run(params),
        fields::RETAKE => retake::run(params),
        other => Err(bench_runner::unknown(fields::PART, other)),
    }
}

fn main() -> ExitCode {
    // The profile of a shipped game unwinds: its cleanup pads are what the measure looks at, and
    // the command checks the panic strategy described.
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(&[bench_runner::PARAMS], &|_, reader| {
            play(reader.text(fields::PROGRAM_PART)?, reader)
        }),
    )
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
    use serde_json::json;

    #[test]
    fn an_unknown_part_is_refused() {
        let params = json!({});
        assert!(play("tir", &ParamsReader::new(&params)).is_err());
    }
}
