//! The measured program of `prep-commandes-reveil`. Its modes:
//!
//! - `describe`: what the build is (level, debug assertions, allocations counted), as JSON;
//! - `run --output <file> …` (options in [`Plan::read`]): the candidates of the wake (module
//!   [`wake`]), paced at each rate, then under contention, idle cores and saturated cores;
//! - `idle --output <file> …` (options in [`idle`]): one form of the entry point at rest, alone
//!   in this process: its threads and the CPU time it takes.
//!
//! A wake, paced: the waker (the frame thread, in its class) sleeps until the wake's time,
//! checks that the receiver saw the previous wake, reads the clock, writes the time and the
//! wake's number, calls the candidate, reads the clock again (the cost of the call). The
//! receiver (the entry point, in its class), back from its wait, reads the clock: the latency is
//! the time since the waker began its call.

mod idle;
mod wake;

use prep_commandes_probe::{
    Args, Load, Series, allocations, logical_cores, nanos, set_class, write_output,
};
use serde_json::json;
use std::process::ExitCode;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};
use wake::{Receiving, Shared};

fn main() -> ExitCode {
    match run_mode() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-commandes-reveil-timed: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_mode() -> Result<(), String> {
    let args = Args::parse(std::env::args().skip(1))?;
    match args.mode() {
        "describe" => {
            println!("{}", prep_commandes_probe::describe());
            Ok(())
        }
        "run" => Plan::read(&args)?.run(),
        "idle" => idle::main(&args),
        other => Err(format!("unknown mode '{other}'")),
    }
}

/// What a run measures.
struct Plan {
    output: String,
    candidates: Vec<String>,
    rates: Vec<u64>,
    wakes: u64,
    warmup: u64,
    loads: Vec<String>,
    load_threads: usize,
    waker_class: String,
    endpoint_class: String,
    contention_threads: usize,
    contention_calls: u64,
    poll_interval: Duration,
    channel_capacity: usize,
    ack_timeout: Duration,
    run: usize,
}

impl Plan {
    fn read(args: &Args) -> Result<Self, String> {
        let candidates = args.list("candidates")?;
        if let Some(unknown) = candidates
            .iter()
            .find(|c| !wake::CANDIDATES.contains(&c.as_str()))
        {
            return Err(format!("unknown candidate '{unknown}'"));
        }
        let loads = args.list("loads")?;
        if loads.iter().any(|l| l != "idle" && l != "saturated") {
            return Err("--loads: idle, saturated".into());
        }
        let load_threads = match args.text("load-threads")? {
            "auto" => logical_cores(),
            _ => args.number("load-threads")?,
        };
        Ok(Self {
            output: args.text("output")?.to_owned(),
            candidates,
            rates: args.numbers("rates")?,
            wakes: args.number("wakes")?,
            warmup: args.number("warmup")?,
            loads,
            load_threads,
            waker_class: args.text("waker-class")?.to_owned(),
            endpoint_class: args.text("endpoint-class")?.to_owned(),
            contention_threads: args.number("contention-threads")?,
            contention_calls: args.number("contention-calls")?,
            poll_interval: Duration::from_micros(args.number("poll-interval-us")?),
            channel_capacity: args.number("channel-capacity")?,
            ack_timeout: Duration::from_millis(args.number("ack-timeout-ms")?),
            run: args.number("run")?,
        })
    }

    fn receiving(&self, capacity: u64) -> Receiving {
        Receiving {
            class: self.endpoint_class.clone(),
            capacity,
            warmup: self.warmup,
            poll_interval: self.poll_interval,
            channel_capacity: self.channel_capacity,
        }
    }

    fn run(&self) -> Result<(), String> {
        let mut candidates = self.candidates.clone();
        let count = candidates.len().max(1);
        candidates.rotate_left(self.run % count);
        let mut loads = self.loads.clone();
        let turns = loads.len().max(1);
        loads.rotate_left(self.run % turns);
        let mut series = Vec::new();
        for load in &loads {
            let threads = if load == "saturated" {
                Some(Load::start(self.load_threads)?)
            } else {
                None
            };
            let mut measured = Vec::new();
            for candidate in &candidates {
                for &rate in &self.rates {
                    measured.push(self.paced(load, candidate, rate));
                }
            }
            if let Some(threads) = threads {
                threads.stop()?;
            }
            for one in measured {
                series.push(one?);
            }
        }
        if self.contention_threads > 0 && self.contention_calls > 0 {
            for candidate in candidates.iter().filter(|c| *c != "T") {
                series.push(self.contention(candidate)?);
            }
        }
        write_output(
            &self.output,
            &json!({
                "describe": prep_commandes_probe::describe(),
                "series": series.iter().map(Series::to_json).collect::<Vec<_>>(),
            }),
        )
    }

    /// Waits until the receiver has seen wake `number`; false past the timeout.
    fn wait_seen(&self, shared: &Shared, number: u64) -> bool {
        if shared.seen() >= number {
            return true;
        }
        let start = Instant::now();
        while shared.seen() < number {
            if start.elapsed() > self.ack_timeout {
                return false;
            }
            thread::sleep(Duration::from_micros(20));
        }
        true
    }

    /// The wakes of one candidate at one rate, from a waker thread in the frame's class.
    fn paced(&self, load: &str, candidate: &str, rate: u64) -> Result<Series, String> {
        let shared = Shared::new();
        let started = wake::start(candidate, &shared, &self.receiving(self.wakes))?;
        let waker = Arc::clone(&started.waker);
        let total = self.wakes + self.warmup;
        let warmup = self.warmup;
        let period = Duration::from_secs(1) / u32::try_from(rate.max(1)).unwrap_or(u32::MAX);
        let shared_waker = Arc::clone(&shared);
        let class = self.waker_class.clone();
        let outcome = thread::scope(|scope| {
            scope
                .spawn(move || -> Result<_, String> {
                    set_class(&class)?;
                    let mut costs = Vec::with_capacity(self.wakes as usize);
                    let (mut late, mut lost, mut refused) = (0u64, 0u64, 0u64);
                    let mut before = None;
                    shared_waker.wait_ready();
                    let start = Instant::now();
                    for number in 1..=total {
                        // Counted from the first timed wake: the warm-up wakes take what a
                        // first use allocates.
                        if number == warmup + 1 {
                            before = allocations();
                        }
                        let due = start + period * u32::try_from(number).unwrap_or(u32::MAX);
                        let now = Instant::now();
                        if due > now {
                            thread::sleep(due - now);
                        } else {
                            late += 1;
                        }
                        if !self.wait_seen(&shared_waker, number - 1) {
                            lost += 1;
                        }
                        let begin = Instant::now();
                        shared_waker.issue(number, begin);
                        let given = waker.wake();
                        let cost = nanos(begin.elapsed());
                        if number > warmup {
                            costs.push(cost);
                            refused += u64::from(!given);
                        }
                    }
                    if !self.wait_seen(&shared_waker, total) {
                        lost += 1;
                    }
                    let after = allocations();
                    Ok((costs, late, lost, refused, before.zip(after)))
                })
                .join()
        });
        let seen = wake::finish(started, &shared)?;
        let (costs, late, lost, refused, counted) =
            outcome.map_err(|_| "the waker panicked".to_owned())??;
        let mut series = Series::new(format!("{load}/{candidate}/{rate}hz"))
            .info("candidate", json!(candidate))
            .info("form", json!(wake::form_of(candidate)))
            .info("load", json!(load))
            .info(
                "load_threads",
                json!(if load == "saturated" {
                    self.load_threads
                } else {
                    0
                }),
            )
            .info("rate_hz", json!(rate))
            .samples("call_ns", &costs)
            .samples("latency_ns", &seen.latencies)
            .counter("wakes", self.wakes)
            .counter("late_wakes", late)
            .counter("unseen_wakes", lost)
            .counter("refused_wakes", refused)
            .counter("empty_returns", seen.empty);
        if let Some((before, after)) = counted {
            let used = after.since(&before);
            series = series
                .counter("allocations_all_threads", used.allocations)
                .counter("reallocations_all_threads", used.reallocations)
                .counter("bytes_allocated_all_threads", used.bytes)
                .counter("counted_wakes", self.wakes);
        }
        Ok(series)
    }

    /// Several wakers call the candidate at once, back to back, on one receiver: what each
    /// call costs when they contend.
    fn contention(&self, candidate: &str) -> Result<Series, String> {
        let shared = Shared::new();
        let started = wake::start(candidate, &shared, &self.receiving(0))?;
        shared.wait_ready();
        // Every waker and this thread: the allocations are read between the barriers, once
        // every waker has made its buffer, and once every call is made.
        let barrier = Barrier::new(self.contention_threads + 1);
        let (before, after, outcomes) = thread::scope(|scope| {
            let workers: Vec<_> = (0..self.contention_threads)
                .map(|_| {
                    let (waker, barrier) = (Arc::clone(&started.waker), &barrier);
                    let class = self.waker_class.clone();
                    let calls = self.contention_calls;
                    scope.spawn(move || -> Result<_, String> {
                        let posed = set_class(&class);
                        let mut costs = Vec::with_capacity(calls as usize);
                        let mut refused = 0u64;
                        barrier.wait();
                        barrier.wait();
                        for _ in 0..calls {
                            let begin = Instant::now();
                            let given = waker.wake();
                            costs.push(nanos(begin.elapsed()));
                            refused += u64::from(!given);
                        }
                        barrier.wait();
                        posed?;
                        Ok((costs, refused))
                    })
                })
                .collect();
            barrier.wait();
            let before = allocations();
            barrier.wait();
            barrier.wait();
            let after = allocations();
            let outcomes: Vec<_> = workers.into_iter().map(|w| w.join()).collect();
            (before, after, outcomes)
        });
        wake::finish(started, &shared)?;
        let mut costs = Vec::new();
        let mut refused = 0;
        for outcome in outcomes {
            let (c, r) = outcome.map_err(|_| "a waker panicked")??;
            costs.extend(c);
            refused += r;
        }
        let mut series = Series::new(format!(
            "contention/{candidate}/{}threads",
            self.contention_threads
        ))
        .info("candidate", json!(candidate))
        .info("form", json!(wake::form_of(candidate)))
        .info("threads", json!(self.contention_threads))
        .samples("call_ns", &costs)
        .counter(
            "calls",
            self.contention_calls * self.contention_threads as u64,
        )
        .counter("refused_wakes", refused);
        if let Some((before, after)) = before.zip(after) {
            let used = after.since(&before);
            series = series
                .counter("allocations_all_threads", used.allocations)
                .counter("reallocations_all_threads", used.reallocations)
                .counter("bytes_allocated_all_threads", used.bytes);
        }
        Ok(series)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(candidates: &str, rates: &str) -> Result<Plan, String> {
        let words = [
            "run",
            "--output",
            "o",
            "--candidates",
            candidates,
            "--rates",
            rates,
            "--wakes",
            "20",
            "--warmup",
            "2",
            "--loads",
            "idle",
            "--load-threads",
            "1",
            "--waker-class",
            "unset",
            "--endpoint-class",
            "unset",
            "--contention-threads",
            "2",
            "--contention-calls",
            "50",
            "--poll-interval-us",
            "1000",
            "--channel-capacity",
            "16",
            "--ack-timeout-ms",
            "1000",
            "--run",
            "0",
        ];
        Args::parse(words.iter().map(|w| (*w).to_owned())).and_then(|a| Plan::read(&a))
    }

    #[test]
    fn unknown_candidates_are_refused() {
        assert!(plan("A1,Z9", "100").is_err());
    }

    /// Every candidate wakes its receiver: each wake is seen, with a latency.
    #[test]
    fn every_candidate_wakes_its_receiver() {
        let plan = plan("A1,B1,C1,C2,C3,T", "2000");
        assert!(plan.is_ok());
        let Ok(plan) = plan else { return };
        for candidate in wake::CANDIDATES {
            let series = plan.paced("idle", candidate, 2000);
            assert!(series.is_ok(), "{candidate}: {:?}", series.err());
            let Ok(series) = series else { return };
            let json = series.to_json();
            assert_eq!(json["counters"]["unseen_wakes"], 0, "{candidate}");
            assert_eq!(
                json["samples"]["latency_ns"].as_array().map(Vec::len),
                Some(20),
                "{candidate}"
            );
            if candidate != "T" {
                assert!(plan.contention(candidate).is_ok(), "{candidate}");
            }
        }
    }
}
