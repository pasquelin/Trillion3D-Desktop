//! The timed program of the preparatory bench `prep-frame-attente`, for one part and one launch.
//! The bench's command (`bench/prep-frame-attente/`) owns the settings and their defaults,
//! builds this program, and runs it part by part (part A once per load, part C once per period);
//! launched alone, it is not a measure.
//!
//! ```text
//! prep-frame-attente-timed --describe
//! prep-frame-attente-timed --part waits|wakes|memory --params <json> --output <file> --raw <file>
//! prep-frame-attente-timed --part sleeper --params <json>
//! ```
//!
//! `--describe` prints what the build was compiled for. `--output` receives the summary of the
//! part, `--raw` every sample. The sleeper (part C) talks with the command on its standard
//! input and output (`sleeper.rs`).

mod class;
mod load;
mod memory;
mod sleeper;
mod stats;
mod waits;
mod wake;

use bench_runner::ParamsReader;
use serde_json::{Value, json};
use std::process::ExitCode;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

/// A value alone on its cache line, so that a thread spinning on one does not slow the writes
/// to another. 128 bytes: the line of the measuring machine's cores, and twice that of most
/// others, so never too small.
#[repr(align(128))]
pub struct Line(pub AtomicU64);

/// Nanoseconds in a second: the one conversion of seconds to nanoseconds of the timed program.
pub const NS_PER_SECOND: u64 = 1_000_000_000;
/// Nanoseconds in a microsecond: the one conversion of nanoseconds to microseconds of the timed
/// program.
pub const NS_PER_US: u64 = 1_000;

// A duration in whole nanoseconds, saturated: written once, in the machine side of the benches.

/// The CPU time of the calling thread.
pub fn thread_cpu() -> Result<Duration, String> {
    cpu_time::ThreadTime::try_now()
        .map(|t| t.as_duration())
        .map_err(|e| format!("thread CPU time: {e}"))
}

/// What this build was compiled for.
fn compiled() -> Value {
    // The description every timed program gives, and the sleeper of spin_sleep and the
    // parallelism the machine offers.
    let sleeper = spin_sleep::SpinSleeper::default();
    let mut compiled = bench_runner::build_description();
    compiled["spin_sleep_default"] = json!({
        "native_accuracy_ns": sleeper.native_accuracy_ns(),
        "spin_strategy": format!("{:?}", sleeper.spin_strategy()),
    });
    compiled["available_parallelism"] =
        json!(std::thread::available_parallelism().map(usize::from).ok());
    compiled
}

fn run() -> Result<(), String> {
    let launch = bench_runner::TimedLaunch::read(&["--part", "--params", "--output", "--raw"])?;
    // The sleeper answers on the standard input and output, as its bench speaks to it: no result
    // to write.
    if !launch.describes() && launch.text("--part")? == "sleeper" {
        return sleeper::run(&ParamsReader::new(&launch.params()?));
    }
    launch.answer(&compiled, Some("--output"), &|reader| {
        let (summary, raw) = match launch.text("--part")? {
            "waits" => waits::run(reader)?,
            "wakes" => wake::run(reader)?,
            "memory" => memory::run(reader)?,
            part => return Err(format!("unknown part '{part}'")),
        };
        launch.write("--raw", &raw)?;
        Ok(summary)
    })
}

fn main() -> ExitCode {
    bench_runner::program_exit("prep-frame-attente-timed", run())
}
