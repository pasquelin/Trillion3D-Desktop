//! The timed loads of the preparatory bench `prep-memoire`, for one build (one global
//! allocator) and one launch. The bench's command (`bench/prep-memoire/`) owns the settings and
//! their defaults, builds this program once per allocator, and runs it several times per build,
//! alternating the launches; launched alone, it runs the loads of one build: it is not a
//! measure.
//!
//! ```text
//! prep-memoire-kernels --describe --sizes <bytes,bytes,...> --sysctl <name>
//! prep-memoire-kernels --params <file.json> --output <file.json>
//! ```
//!
//! `--describe` prints what the build was compiled for and runs (its allocator, the version of
//! mimalloc, its counter, the step of its clock, the malloc zones of the process once it has
//! allocated one block of each of `--sizes`, and one reading of the pressure `--sysctl` names).
//! The parameters file is a JSON object written by the command: the parts to run (`parts`), the
//! settings in lower case, and the samples, rounds and seeds of this launch. The output holds,
//! for each case, its samples (or histogram) per metric and its readings; the statistics are
//! the command's, over every launch.
//!
//! Whatever the parts, the first thing `main` does is read the memory of the process and time
//! its first allocations (A6), before the parameters are read: that reading allocates.
//!
//! The parts that need a process of their own run alone in theirs: `A5` (which also writes
//! A6), `A6` alone, and `D1-monotony` (whether `quanta` starts a thread: before any other).
//!
//! Every output, and `--describe`, says which options of mimalloc the process received from its
//! environment (`allocator_environment`): the command gives the purge delay at zero to the
//! launches of the mode `purge-zero` alone (`purge_delay_zero` in their parameters), and a
//! launch so marked refuses to run without it.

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

use harness::{Job, Params, Record, interleave};
use serde_json::{Value, json};
use std::hint::black_box;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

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
    /// The step of the clock, in ns: a duration timed alone is a whole number of steps. Read by
    /// [`clock_step`] (`bench_runner::clock_step_ns`), the mean of the changes of one step, not
    /// the smallest gap.
    pub clock_step_ns: f64,
}

/// What the counter of a counting build that counts the whole process (`cap`, `stats_alloc`)
/// shows as `main` begins: what Rust's start-up allocated, before `main`; `None` elsewhere.
#[derive(Clone, Copy)]
struct BeforeMain {
    /// Bytes allocated so far, freed or not.
    bytes_allocated: Option<u64>,
    /// Bytes allocated and not freed.
    bytes_live: Option<i64>,
}

impl BeforeMain {
    /// Its samples, in `record`, for the builds that count.
    fn write(self, record: &mut Record) {
        if let Some(bytes) = self.bytes_allocated {
            record.samples("bytes_allocated_before_main", "bytes", &[bytes as f64]);
        }
        if let Some(bytes) = self.bytes_live {
            record.samples("bytes_live_at_main", "bytes", &[bytes as f64]);
        }
    }
}

/// A6: the process as `main` finds it, and its first allocations.
struct Startup {
    before_main: BeforeMain,
    /// When `main` began, by the clock of the system (the one of the start time).
    main_entered: SystemTime,
    at_main: platform::Memory,
    threads_at_main: Option<u64>,
    first_small: Duration,
    first_large: Duration,
    after: platform::Memory,
}

fn startup() -> Startup {
    // First of all, what the counter of a counting build saw before `main`: what Rust's
    // start-up allocated. Neither reading allocates.
    let before_main = BeforeMain {
        bytes_allocated: global::process_count().and_then(|c| c.bytes),
        bytes_live: global::live_bytes(),
    };
    let main_entered = SystemTime::now();
    let at_main = platform::memory();
    let threads_at_main = platform::threads();
    let start = Instant::now();
    let small = black_box(Box::new([1u8; FIRST_SMALL_BYTES]));
    let first_small = start.elapsed();
    // The allocation alone, and one write: not the filling of its pages.
    let start = Instant::now();
    let mut large: Vec<u8> = Vec::with_capacity(FIRST_LARGE_BYTES);
    large.push(1);
    let large = black_box(large);
    let first_large = start.elapsed();
    let after = platform::memory();
    drop(small);
    drop(large);
    Startup {
        before_main,
        main_entered,
        at_main,
        threads_at_main,
        first_small,
        first_large,
        after,
    }
}

impl Startup {
    /// A6 of this process, under the name of its allocator (the name A5 gives its cases too); in
    /// a process of A5, with its mode, so that each mode's A6 is read apart (the mode
    /// `purge-zero` among them).
    fn record(&self, clock_step_ns: f64, p: &Params, in_a5: bool) -> Result<Record, String> {
        let mut params = json!({
            "first_small_bytes": FIRST_SMALL_BYTES,
            "first_large_bytes": FIRST_LARGE_BYTES,
        });
        if in_a5 {
            params["mode"] = json!(p.text("a5_mode")?);
        }
        let mut r = Record::new("A6", global::ALLOCATOR, params);
        let mib = harness::mib_or_nan;
        // From the start of the process to `main`: every allocator is set up there. One set up
        // by a constructor (mimalloc) before `main`; one set up at its first call (jemalloc,
        // snmalloc) by the first allocation of Rust's start-up, which comes before `main` too:
        // the counting builds show it (`bytes_allocated_before_main`). The first allocation
        // `main` makes finds it ready.
        self.before_main.write(&mut r);
        let to_main = platform::process_start()
            .and_then(|start| self.main_entered.duration_since(start).ok())
            .map_or(f64::NAN, |d| d.as_secs_f64() * 1e6);
        r.samples("start_to_main_us", "us", &[to_main]);
        r.resolution("start_to_main_us", 1.0);
        for (name, took) in [
            ("first_small_allocation_us", self.first_small),
            ("first_large_allocation_us", self.first_large),
        ] {
            r.samples(name, "us", &[took.as_secs_f64() * 1e6]);
            r.resolution(name, clock_step_ns / 1e3);
        }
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
        r.samples(
            "resident_after_first_allocations_mib",
            "MiB",
            &[mib(self.after.resident)],
        );
        r.note(json!({ "threads_at_main": self.threads_at_main }));
        Ok(r)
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

/// What the command line asks for.
enum Asked {
    /// `--describe`: the sizes of the blocks allocated before the zones are read, and the
    /// pressure reading to try.
    Describe { sizes: Vec<usize>, sysctl: String },
    /// A launch: its parameters and its output.
    Launch { params: PathBuf, output: PathBuf },
}

fn arguments() -> Result<Asked, String> {
    let mut args = std::env::args().skip(1);
    let (mut describe, mut sizes, mut sysctl, mut params, mut output) =
        (false, None, None, None, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--describe" => describe = true,
            "--sizes" => sizes = Some(value()?),
            "--sysctl" => sysctl = Some(value()?),
            "--params" => params = Some(value()?),
            "--output" => output = Some(value()?),
            _ => {
                return Err(format!(
                    "unknown argument '{arg}'; see the head of src/main.rs"
                ));
            }
        }
    }
    match (describe, sizes, sysctl, params, output) {
        (true, Some(sizes), Some(sysctl), None, None) => Ok(Asked::Describe {
            sizes: sizes
                .split(',')
                .map(|s| s.trim().parse().map_err(|_| format!("--sizes: '{s}'")))
                .collect::<Result<_, _>>()?,
            sysctl,
        }),
        (false, None, None, Some(p), Some(o)) => Ok(Asked::Launch {
            params: p.into(),
            output: o.into(),
        }),
        _ => Err("--describe --sizes … --sysctl …, or --params … --output …".into()),
    }
}

fn run(started: Startup) -> Result<(), String> {
    let (params_path, output) = match arguments()? {
        Asked::Describe { sizes, sysctl } => {
            println!("{}", describe(&sizes, &sysctl)?);
            return Ok(());
        }
        Asked::Launch { params, output } => (params, output),
    };
    let text = std::fs::read_to_string(&params_path)
        .map_err(|e| format!("{}: {e}", params_path.display()))?;
    let values = match serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())? {
        Value::Object(map) => map,
        _ => return Err("the parameters are not a JSON object".into()),
    };
    let p = Params::new(values);
    let allocator = p.text("allocator")?;
    if allocator != global::ALLOCATOR {
        return Err(format!(
            "this build runs {}, the parameters are for {allocator}",
            global::ALLOCATOR
        ));
    }
    // A launch of the mode `purge-zero` is one only if its process received the delay at zero
    // (the command gives it to that process alone); the others are checked by the command, from
    // what the output says this process saw.
    if p.flag("purge_delay_zero")? && !global::sees_purge_delay_zero() {
        return Err(format!(
            "a launch of the mode purge-zero must receive {}={} and no other variable of \
             mimalloc; it received {}",
            global::PURGE_DELAY_VARIABLE,
            global::PURGE_DELAY_ZERO,
            Value::Object(global::allocator_environment())
        ));
    }
    let parts = p.names("parts")?;
    let has = |name: &str| parts.iter().any(|x| x == name);
    let clock_step_ns = clock_step()?;
    // The cache line of the machine, read once by a launch of B or G alone, before its loads:
    // the line they are checked against is the one published.
    let mut machine_line: Option<Result<u64, String>> = None;
    let timing = Timing {
        samples: p.size("samples")?,
        rounds: p.size("rounds")?.max(1),
        sample: p.millis("sample_ms")?,
        warmup: p.millis("warmup_ms")?,
        clock_step_ns,
    };
    let order_seed = p.whole("order_seed")?;
    let counting = global::COUNTER.is_some();
    let mut records: Vec<Record> = Vec::new();

    if has("A5") {
        // A process of its own: nothing else ran before its allocations.
        records.push(started.record(clock_step_ns, &p, true)?);
        records.push(part_a::a5(&part_a::Release::read(
            &p,
            &output,
            clock_step_ns,
        )?));
    } else if has("A6") {
        records.push(started.record(clock_step_ns, &p, false)?);
    } else if has("D1-monotony") {
        // A process of its own, before any other thread is made: whether `quanta` starts one.
        records.extend(part_d::monotony(&p)?);
    } else {
        if has("B") || has("G") {
            // What each of their threads writes sits on lines of its own: refused on a machine
            // whose line is wider (the command refuses it before any measure; a second net).
            let line = platform::cache_line_bytes();
            harness::check_own_lines(&line)?;
            machine_line = Some(line);
        }
        // Any lifetime of the cases: what one group borrows is not held through the next.
        let mut group = |label: &str, cases: Vec<(Record, Job<'_>)>| -> Result<(), String> {
            records.extend(interleave(timing.rounds, order_seed, label, cases)?);
            Ok(())
        };
        if ["A1", "A2", "A3", "A4"].iter().any(|x| has(x)) {
            group("part A", part_a::cases(&p, &parts, &timing)?)?;
        }
        if has("B") {
            // The bytes the slices of B are copied from: made once, lent to every case of B,
            // freed before the parts that follow.
            let source = part_b::source(&p)?;
            group("part B", part_b::cases(&p, &timing, &source, counting)?)?;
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
            group("part G", part_g::cases(&p, &timing)?)?;
        }
        if has("E") {
            records.extend(part_e::exactness(&p)?);
        }
    }
    let result = json!({
        "compiled": compiled(clock_step_ns, machine_line.as_ref()),
        "allocator_environment": global::allocator_environment(),
        "params": p.as_json(),
        "cases": records.iter().map(Record::to_json).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string(&result).map_err(|e| e.to_string())?;
    std::fs::write(&output, text + "\n").map_err(|e| format!("{}: {e}", output.display()))
}

/// The step of `Instant` on this machine, in ns, read the one way every bench shares
/// (`bench_runner::clock_step_ns`, over the changes every bench takes by default,
/// `bench_runner::DEFAULT_CLOCK_STEP_CHANGES`).
fn clock_step() -> Result<f64, String> {
    bench_runner::clock_step_ns(bench_runner::DEFAULT_CLOCK_STEP_CHANGES)
        .ok_or_else(|| "the step of the clock could not be read".to_owned())
}

/// What this build was compiled for, the allocator it runs, the step of its clock, and the
/// cache line of the machine as read once by the caller (`machine_line`; `None` for a launch
/// that runs neither B nor G, which does not read it).
fn compiled(clock_step_ns: f64, machine_line: Option<&Result<u64, String>>) -> Value {
    json!({
        "allocator": global::ALLOCATOR,
        "counter": global::COUNTER,
        // The step every resolution reads: the mean of the changes of one step
        // (`bench_runner::clock_step_ns`). Published before as `clock_step_median_ns` (a median
        // of probes, with the smallest gap beside it, `clock_step_smallest_ns`), and by the first
        // measure as `clock_step_ns` (the smallest gap alone).
        "clock_step_mean_ns": clock_step_ns,
        "mimalloc_version": global::mimalloc_version(),
        // What each thread of B and G writes is aligned to the first; the machine's line is
        // the second (`null` when unread or not read; the command refuses a build of B or G
        // whose `--describe` gives none).
        "own_line_bytes": harness::LINE_BYTES,
        "machine_cache_line_bytes": machine_line.and_then(|line| line.as_ref().ok()),
        // Why it could not be read, when it was read and failed, as `pressure_reading` says.
        "machine_cache_line_error": machine_line.and_then(|line| line.as_ref().err()),
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
        "debug_assertions": cfg!(debug_assertions),
    })
}

/// [`compiled`], the malloc zones of the process once it holds one block of each of `sizes`
/// (the sizes the loads allocate), and one reading of the pressure `sysctl` names (D2), a whole
/// number, or why it failed: the command tries it on each build, before any measure. An error
/// when the step of the clock cannot be read.
fn describe(sizes: &[usize], sysctl: &str) -> Result<Value, String> {
    let blocks: Vec<Vec<u8>> = sizes.iter().map(|&n| vec![1u8; n]).collect();
    black_box(&blocks);
    let mut out = compiled(clock_step()?, Some(&platform::cache_line_bytes()));
    out["allocator_environment"] = Value::Object(global::allocator_environment());
    out["malloc_zones"] = platform::malloc_zones();
    out["pressure_reading"] = match platform::read_sysctl_whole(sysctl) {
        Ok(value) => json!({ "name": sysctl, "value": value }),
        Err(error) => json!({ "name": sysctl, "error": error }),
    };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_allocated_before_main_is_published_where_the_build_counts_it() {
        let samples = |before: BeforeMain| {
            let mut r = Record::new("A6", "x", json!({}));
            before.write(&mut r);
            let metrics = r.to_json()["metrics"].clone();
            (
                metrics["bytes_allocated_before_main"]["samples"].clone(),
                metrics["bytes_live_at_main"]["samples"].clone(),
            )
        };
        let counted = BeforeMain {
            bytes_allocated: Some(612),
            bytes_live: Some(600),
        };
        assert_eq!(samples(counted), (json!([612.0]), json!([600.0])));
        let uncounted = BeforeMain {
            bytes_allocated: None,
            bytes_live: None,
        };
        assert_eq!(samples(uncounted), (Value::Null, Value::Null));
        // The builds that count the whole process read it; the others do not.
        let read = startup().before_main;
        let whole_process = matches!(global::COUNTER, Some("cap" | "stats_alloc"));
        assert_eq!(read.bytes_allocated.is_some(), whole_process);
        assert_eq!(read.bytes_live.is_some(), whole_process);
    }
}
