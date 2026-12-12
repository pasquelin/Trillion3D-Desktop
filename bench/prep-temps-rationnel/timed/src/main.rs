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

use std::process::ExitCode;

fn main() -> ExitCode {
    bench_runner::program_exit(
        "prep-temps-rationnel-timed",
        bench_runner::printed_launch(&["--part", "--params"], &|launch, reader| match launch
            .text("--part")?
        {
            "cost" => cost::run(reader),
            "drift" => drift::run(reader),
            "timecode" => timecode::run(reader),
            part => Err(format!("unknown part '{part}'")),
        }),
    )
}
