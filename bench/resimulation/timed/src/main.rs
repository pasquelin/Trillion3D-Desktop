//! The measured program of the bench `resimulation`, for one part and one launch. The bench's command
//! (`bench/resimulation/`) owns the settings and their defaults, builds this program and runs it;
//! launched alone, it is not a measure.
//!
//! ```text
//! resimulation-timed --describe
//! resimulation-timed --part bursts --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; a part prints its result, one JSON object
//! on the standard output. Nothing is written to a file.

mod bursts;
mod fields;
mod load;
mod rig;

use std::process::ExitCode;

fn main() -> ExitCode {
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(
            &[bench_runner::PART_OPTION, bench_runner::PARAMS],
            &|launch, reader| match launch.text(bench_runner::PART_OPTION)? {
                fields::BURSTS => bursts::run(reader),
                part => Err(bench_runner::unknown("part", part)),
            },
        ),
    )
}
