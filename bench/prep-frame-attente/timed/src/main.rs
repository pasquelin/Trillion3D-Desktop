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

/// A duration in whole nanoseconds; a duration past 584 years is held at the largest.
pub fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// The CPU time of the calling thread.
pub fn thread_cpu() -> Result<Duration, String> {
    cpu_time::ThreadTime::try_now()
        .map(|t| t.as_duration())
        .map_err(|e| format!("thread CPU time: {e}"))
}

/// What this build was compiled for.
fn compiled() -> Value {
    let sleeper = spin_sleep::SpinSleeper::default();
    json!({
        "debug_assertions": cfg!(debug_assertions),
        "target_arch": std::env::consts::ARCH,
        // A few extensions of each architecture the engine targets: the command checks that
        // each is on exactly when the level read turns it on, and that one at least is on.
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
            "sse2": cfg!(target_feature = "sse2"),
            "sse4.2": cfg!(target_feature = "sse4.2"),
            "avx2": cfg!(target_feature = "avx2"),
            "fma": cfg!(target_feature = "fma"),
            "avx512f": cfg!(target_feature = "avx512f"),
        },
        "spin_sleep_default": {
            "native_accuracy_ns": sleeper.native_accuracy_ns(),
            "spin_strategy": format!("{:?}", sleeper.spin_strategy()),
        },
        "available_parallelism": std::thread::available_parallelism().map(usize::from).ok(),
    })
}

fn arguments() -> Result<Vec<(String, String)>, String> {
    let mut args = std::env::args().skip(1);
    let mut given = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => given.push((arg, String::new())),
            "--part" | "--params" | "--output" | "--raw" => {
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
    let reader = ParamsReader(&params);
    let (summary, raw) = match part.as_str() {
        "sleeper" => return sleeper::run(&reader),
        "waits" => waits::run(&reader)?,
        "wakes" => wake::run(&reader)?,
        "memory" => memory::run(&reader)?,
        _ => return Err(format!("unknown part '{part}'")),
    };
    let write = |path: String, value: &Value| {
        std::fs::write(&path, value.to_string()).map_err(|e| format!("{path}: {e}"))
    };
    write(
        get("--output")?,
        &json!({ "compiled": compiled(), "params": params, "result": summary }),
    )?;
    write(get("--raw")?, &raw)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-frame-attente-timed: {message}");
            ExitCode::FAILURE
        }
    }
}
