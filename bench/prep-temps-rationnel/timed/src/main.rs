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
mod fields;
mod forms;
mod params;
mod span;
mod stats;
mod timecode;

use std::process::ExitCode;

fn main() -> ExitCode {
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(
            &[bench_runner::PART_OPTION, bench_runner::PARAMS],
            &|launch, reader| match launch.text(bench_runner::PART_OPTION)? {
                fields::COST => cost::run(reader),
                fields::DRIFT => drift::run(reader),
                fields::TIMECODE => timecode::run(reader),
                part => Err(bench_runner::unknown(fields::PART, part)),
            },
        ),
    )
}
