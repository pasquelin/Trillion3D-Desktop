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

mod candidates;
mod count;
mod fields;
mod mixes;
mod participants;
mod percentiles;
mod placement;
mod platform;
mod pools;
// The options the command gives the probe, one file for both.
mod probe_options;
mod queues;
mod stats;
mod stealing;
mod throttle;
mod topology;
mod wake;

use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};
use std::process::ExitCode;

/// Every allocation of the process passes here and is counted.
#[global_allocator]
static GLOBAL: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;

fn main() -> ExitCode {
    stats::start_clock();
    let words: Vec<String> = std::env::args().skip(1).collect();
    bench_runner::program_exit(env!("CARGO_PKG_NAME"), run(&words))
}

fn run(words: &[String]) -> Result<(), String> {
    if words.first().map(String::as_str) == Some(bench_runner::DESCRIBE_OPTION) {
        // What this build was compiled for: the bench's command checks it before measuring.
        println!("{}", bench_runner::build_description());
        return Ok(());
    }
    let args = bench_runner::arguments::Args::parse(words.iter().cloned())?;
    let output = args.text("output")?;
    let result = match args.mode() {
        fields::PLACEMENT => placement::run(&args)?,
        fields::WAKE => wake::run(&args)?,
        fields::CALIBRATE => wake::calibrate(&args)?,
        fields::BURN => wake::burn(&args)?,
        fields::QUEUES => queues::run(&args)?,
        fields::STEALING => stealing::run(&args)?,
        fields::THROTTLE => throttle::run(&args)?,
        fields::POOLS => pools::run(&args)?,
        fields::TOPOLOGY => topology::run(&args)?,
        fields::ENERGY => platform::energy(),
        other => return Err(bench_runner::unknown(fields::PART, other)),
    };
    args.finish()?;
    bench_runner::write_json(std::path::Path::new(&output), &result)
}
