//! The measured program of the bench `frame-pipeline`, for one part and one launch. The bench's
//! command (`bench/frame-pipeline/`) owns the settings and their defaults, builds this program and
//! runs it; launched alone, it is not a measure.
//!
//! ```text
//! frame-pipeline-timed --describe
//! frame-pipeline-timed --part graph-replaced --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for; a part prints its result, one JSON object
//! on the standard output. Nothing is written to a file.

mod fields;
mod graph_replaced;
mod rig;

use std::process::ExitCode;

fn main() -> ExitCode {
    bench_runner::program_exit(
        env!("CARGO_PKG_NAME"),
        bench_runner::printed_launch(
            &[bench_runner::PART_OPTION, bench_runner::PARAMS],
            &|launch, reader| match launch.text(bench_runner::PART_OPTION)? {
                fields::GRAPH_REPLACED => graph_replaced::run(reader),
                part => Err(bench_runner::unknown("part", part)),
            },
        ),
    )
}
