//! Part C: a process whose one thread waits, by W1 (`park_timeout`), for periodic deadlines on
//! a grid (or with no deadline at all, by `park`). The command watches it from outside (`top`)
//! and tells it, on its standard input, when to start and when to stop counting.
//!
//! The dialogue, one line each way: this process prints `ready` once its waiting thread is
//! started (spawned: not proof that it already waits; the command's settle time covers that);
//! the command writes `start`, this process reads its CPU time and the thread's wake count and
//! prints `started`; the command writes `stop`, this process reads them again and prints its
//! result as one JSON line, then ends. Between `start` and `stop`, the main thread is blocked on
//! its input and the waiting thread is the only one to wake.

use crate::fields;
use bench_runner::NANOS_PER_SECOND;
use bench_runner::ParamsReader;
use bench_runner::whole_nanos;
use cpu_time::ProcessTime;
use serde_json::json;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Counted by the waiting thread, read by the main thread at `start` and `stop`.
static COUNTS: Counts = Counts {
    returns: AtomicU64::new(0),
    early: AtomicU64::new(0),
};

struct Counts {
    /// Returns from the wait.
    returns: AtomicU64,
    /// Returns before the deadline asked for.
    early: AtomicU64,
}

/// The waiting thread: W1 on a grid of `period_ns`, or `park` with no deadline when it is 0.
fn wait_forever(period_ns: u64, counts: &Counts) {
    if period_ns == 0 {
        loop {
            thread::park();
            counts.returns.fetch_add(1, Ordering::Relaxed);
        }
    }
    let t0 = Instant::now();
    let mut n: u64 = 1;
    loop {
        // `n · period` from the start each time, never a sum of steps: the grid does not drift.
        let deadline = t0 + Duration::from_nanos(n.saturating_mul(period_ns));
        let mut now = Instant::now();
        while now < deadline {
            thread::park_timeout(deadline - now);
            counts.returns.fetch_add(1, Ordering::Relaxed);
            now = Instant::now();
            if now < deadline {
                counts.early.fetch_add(1, Ordering::Relaxed);
            }
        }
        n += 1;
    }
}

fn line(input: &mut impl BufRead) -> Result<String, String> {
    let mut text = String::new();
    input.read_line(&mut text).map_err(|e| e.to_string())?;
    Ok(text.trim().to_owned())
}

fn say(text: &str) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}")
        .and_then(|()| out.flush())
        .map_err(|e| e.to_string())
}

fn process_cpu() -> Result<Duration, String> {
    ProcessTime::try_now()
        .map(|t| t.as_duration())
        .map_err(|e| format!("process CPU time: {e}"))
}

/// Runs the sleeping process; never returns before `stop` (or an error).
pub fn run(r: &ParamsReader) -> Result<(), String> {
    let period_ns = r.whole(fields::PERIOD_NS)?;
    let counts = &COUNTS;
    // Detached: it waits until the process ends.
    thread::Builder::new()
        .name("waiting".into())
        .spawn(move || wait_forever(period_ns, counts))
        .map_err(|e| e.to_string())?;
    say(fields::READY)?;
    let mut input = std::io::stdin().lock();
    let expect = |input: &mut _, word: &str| -> Result<(), String> {
        let got = line(input)?;
        if got == word {
            Ok(())
        } else {
            Err(format!("expected '{word}' on the input, read '{got}'"))
        }
    };
    expect(&mut input, fields::START)?;
    let (cpu0, start) = (process_cpu()?, Instant::now());
    let (returns0, early0) = (
        counts.returns.load(Ordering::Relaxed),
        counts.early.load(Ordering::Relaxed),
    );
    say(fields::STARTED)?;
    expect(&mut input, fields::STOP)?;
    let (cpu1, wall) = (process_cpu()?, start.elapsed());
    let returns = counts.returns.load(Ordering::Relaxed) - returns0;
    let early = counts.early.load(Ordering::Relaxed) - early0;
    let seconds = wall.as_secs_f64();
    say(&json!({
        fields::PERIOD_NS: period_ns,
        "wall_ns": whole_nanos(wall),
        "process_cpu_ns": whole_nanos(cpu1.saturating_sub(cpu0)),
        fields::PROCESS_CPU_PER_SECOND: cpu1.saturating_sub(cpu0).as_secs_f64() * NANOS_PER_SECOND as f64 / seconds,
        "thread_returns": returns,
        "thread_returns_per_second": returns as f64 / seconds,
        "early_returns": early,
    })
    .to_string())
}
