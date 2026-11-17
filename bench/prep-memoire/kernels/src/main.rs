//! The timed loads of the preparatory bench `prep-memoire`, for one build (one global
//! allocator) and one launch. The bench's command (`bench/prep-memoire/`) owns the settings and
//! their defaults, builds this program once per allocator, and runs it several times per build,
//! alternating the builds; launched alone, it is not a measure.
//!
//! ```text
//! prep-memoire-kernels --describe
//! prep-memoire-kernels --params <file.json> --output <file.json>
//! ```
//!
//! `--describe` prints what the build was compiled for and runs (its allocator, the version of
//! mimalloc, its counter, the malloc zones of the process). The parameters file is a JSON
//! object written by the command: the parts to run (`parts`), the settings in lower case, and
//! the samples, rounds and seeds of this launch. The output holds, for each case, its samples
//! (or histogram) per metric and its readings; the statistics are the command's, over every
//! launch.
//!
//! Whatever the parts, the first thing `main` does is read the memory of the process and time
//! its first allocations (A6), before the parameters are read: that reading allocates.

mod global;
mod harness;
mod part_a;
mod part_b;
mod part_c;
mod part_d;
mod part_e;
mod part_f;
mod part_g;
mod platform;
mod pools;

use harness::{Params, Record, interleave};
use serde_json::{Value, json};
use std::hint::black_box;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Runs `$body` with `$W` a constant equal to `$words`, among the object sizes the bench
/// builds (16 to 512 bytes, powers of two); `Err` for another size.
#[macro_export]
macro_rules! with_words {
    ($words:expr, $W:ident, $body:block) => {
        match $words {
            2 => {
                const $W: usize = 2;
                Ok($body)
            }
            4 => {
                const $W: usize = 4;
                Ok($body)
            }
            8 => {
                const $W: usize = 8;
                Ok($body)
            }
            16 => {
                const $W: usize = 16;
                Ok($body)
            }
            32 => {
                const $W: usize = 32;
                Ok($body)
            }
            64 => {
                const $W: usize = 64;
                Ok($body)
            }
            other => Err(format!(
                "an object of {} bytes is not built; sizes: 16, 32, 64, 128, 256, 512",
                other * 8
            )),
        }
    };
}

/// The bytes of the first allocation timed at startup (A6), and of the first large one. Not
/// settings: they are timed before the settings can be read.
const FIRST_SMALL_BYTES: usize = 16;
const FIRST_LARGE_BYTES: usize = 1 << 20;

/// How the samples of a launch are taken, shared by every part.
pub struct Timing {
    /// Samples per case (per thread, for a threaded load) in this launch.
    pub samples: usize,
    /// Rounds that interleave the cases of a group in this launch.
    pub rounds: usize,
    /// Least duration of a sample bounded by time.
    pub sample: Duration,
    /// Warm-up of a case in each round.
    pub warmup: Duration,
}

/// A6: the process as `main` finds it, and its first allocations.
struct Startup {
    at_main: platform::Memory,
    threads_at_main: Option<u64>,
    first_small: Duration,
    first_large: Duration,
    after: platform::Memory,
}

fn startup() -> Startup {
    let at_main = platform::memory();
    let threads_at_main = platform::threads();
    let start = Instant::now();
    let small = black_box(Box::new([1u8; FIRST_SMALL_BYTES]));
    let first_small = start.elapsed();
    let start = Instant::now();
    let large = black_box(vec![1u8; FIRST_LARGE_BYTES]);
    let first_large = start.elapsed();
    let after = platform::memory();
    drop(small);
    drop(large);
    Startup {
        at_main,
        threads_at_main,
        first_small,
        first_large,
        after,
    }
}

impl Startup {
    fn record(&self) -> Record {
        let mut r = Record::new(
            "A6",
            global::ALLOCATOR,
            json!({ "first_small_bytes": FIRST_SMALL_BYTES, "first_large_bytes": FIRST_LARGE_BYTES }),
        );
        let mib = |m: Option<u64>| m.map_or(f64::NAN, harness::mib);
        r.samples(
            "first_small_allocation_us",
            "us",
            &[self.first_small.as_secs_f64() * 1e6],
        );
        r.samples(
            "first_large_allocation_us",
            "us",
            &[self.first_large.as_secs_f64() * 1e6],
        );
        r.samples(
            "footprint_at_main_mib",
            "MiB",
            &[mib(self.at_main.footprint)],
        );
        r.samples("resident_at_main_mib", "MiB", &[mib(self.at_main.resident)]);
        r.samples(
            "footprint_after_first_allocations_mib",
            "MiB",
            &[mib(self.after.footprint)],
        );
        r.note(json!({ "threads_at_main": self.threads_at_main }));
        r
    }
}

fn main() -> ExitCode {
    let started = startup();
    match run(started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-memoire-kernels: {message}");
            ExitCode::from(2)
        }
    }
}

fn arguments() -> Result<Option<(PathBuf, PathBuf)>, String> {
    let mut args = std::env::args().skip(1);
    let (mut params, mut output) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--describe" => return Ok(None),
            "--params" => params = Some(args.next().ok_or("--params needs a value")?),
            "--output" => output = Some(args.next().ok_or("--output needs a value")?),
            _ => {
                return Err(format!(
                    "unknown argument '{arg}'; see the head of src/main.rs"
                ));
            }
        }
    }
    match (params, output) {
        (Some(p), Some(o)) => Ok(Some((p.into(), o.into()))),
        _ => Err("--params and --output are required".into()),
    }
}

fn run(started: Startup) -> Result<(), String> {
    let Some((params_path, output)) = arguments()? else {
        println!("{}", describe());
        return Ok(());
    };
    let text = std::fs::read_to_string(&params_path)
        .map_err(|e| format!("{}: {e}", params_path.display()))?;
    let values = match serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())? {
        Value::Object(map) => map,
        _ => return Err("the parameters are not a JSON object".into()),
    };
    let p = Params::new(values);
    if p.text("allocator")? != global::ALLOCATOR {
        return Err(format!(
            "this build runs {}, the parameters are for {}",
            global::ALLOCATOR,
            p.text("allocator")?
        ));
    }
    let parts = p.names("parts")?;
    let has = |name: &str| parts.iter().any(|x| x == name);
    let timing = Timing {
        samples: p.size("samples")?,
        rounds: p.size("rounds")?.max(1),
        sample: p.millis("sample_ms")?,
        warmup: p.millis("warmup_ms")?,
    };
    let order_seed = p.whole("order_seed")?;
    let counting = global::COUNTER.is_some();
    let mut records: Vec<Record> = Vec::new();

    if has("A5") {
        // A process of its own: nothing else ran before its allocations.
        records.push(started.record());
        records.push(part_a::a5(&part_a::Release::read(&p)?));
    } else {
        // First, before any other thread is made: whether `quanta` starts one.
        if has("D1") {
            records.extend(part_d::monotony(&p)?);
        }
        let mut group = |label: &str, cases| -> Result<(), String> {
            records.extend(interleave(timing.rounds, order_seed, label, cases)?);
            Ok(())
        };
        if ["A1", "A2", "A3", "A4"].iter().any(|x| has(x)) {
            group("part A", part_a::cases(&p, &parts, &timing)?)?;
        }
        if has("B") {
            group("part B", part_b::cases(&p, &timing, counting)?)?;
        }
        if has("C") {
            group("part C", part_c::cases(&p, &timing)?)?;
        }
        if has("D1") {
            group("part D1", part_d::clock_cases(&timing))?;
        }
        if has("D2") {
            group("part D2", part_d::pressure(&p, &timing, counting)?)?;
        }
        if has("F") {
            group("part F", part_f::cases(&p, &timing)?)?;
        }
        if has("G") {
            group("part G", part_g::cases(&p)?)?;
        }
        if has("E") {
            records.extend(part_e::exactness(&p)?);
        }
    }
    let result = json!({
        "compiled": compiled(),
        "params": p.as_json(),
        "cases": records.iter().map(Record::to_json).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string(&result).map_err(|e| e.to_string())?;
    std::fs::write(&output, text + "\n").map_err(|e| format!("{}: {e}", output.display()))
}

/// What this build was compiled for, and the allocator it runs.
fn compiled() -> Value {
    json!({
        "allocator": global::ALLOCATOR,
        "counter": global::COUNTER,
        "mimalloc_version": global::mimalloc_version(),
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
        "debug_assertions": cfg!(debug_assertions),
    })
}

/// [`compiled`], and the malloc zones of the process after a few allocations of each size class
/// the loads use.
fn describe() -> Value {
    let blocks: Vec<Vec<u8>> = [16usize, 1024, 128 << 10, 4 << 20]
        .iter()
        .map(|&n| vec![1u8; n])
        .collect();
    black_box(&blocks);
    let mut out = compiled();
    out["malloc_zones"] = platform::malloc_zones();
    out
}
