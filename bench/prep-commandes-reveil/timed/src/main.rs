//! The measured program of `prep-commandes-reveil`. Its modes:
//!
//! - `describe`: what the build is (level, debug assertions, allocations counted), as JSON;
//! - `run --output <file> …` (options in [`Plan::read`]): the candidates of the wake (module
//!   [`wake`]), paced at each rate, then under contention, idle cores and saturated cores;
//! - `idle --output <file> …` (options in [`idle`]): one form of the entry point at rest, alone
//!   in this process: its threads and the CPU time it takes.
//!
//! A wake, paced: the waker (the frame thread, in its class) sleeps until the wake's slot (a
//! frame boundary: one slot every `1 / rate`; a slot already passed before the waker sleeps is
//! skipped, the wake goes to the next one and is counted late). At the boundary, if the
//! receiver has not seen the previous wake, the waker waits until it has, counts this wake late
//! and sleeps until the next boundary. Then it reads the clock and writes that time and the
//! wake's number (the issue), reads the clock again, calls the candidate, and reads the clock a
//! third time: the cost of the call alone, the issue left out. T has no call: for T, the issue
//! itself is timed, between two reads of the clock, as its call. The receiver (the entry point,
//! in its class), back from its wait, reads the wake's number, then the clock: the latency is
//! the time since the waker issued the wake, just before its call (for T, from the start of
//! the issue). While the receiver wakes, the waker sleeps.

mod candidates;
mod counters;
mod fields;
mod idle;
mod series_ids;
mod wake;

use bench_runner::whole_nanos;
use prep_commandes_probe::{Allocations, Args, Load, Series, allocations, set_class};
use serde_json::{Value, json};
use std::process::ExitCode;
use std::sync::Barrier;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use wake::{Seen, Shared, Started};

/// The pause between two looks of the waker at whether the receiver saw a wake: short beside
/// the latencies looked for, and taken only when a boundary finds the previous wake unseen
/// (the wake about to be sent is then late) or at the end of a series.
const SEEN_LOOK: Duration = Duration::from_micros(20);

fn main() -> ExitCode {
    bench_runner::program_exit(env!("CARGO_PKG_NAME"), run_mode())
}

fn run_mode() -> Result<(), String> {
    let args = Args::parse(std::env::args().skip(1))?;
    match args.mode() {
        fields::DESCRIBE => prep_commandes_probe::print_description(),
        fields::RUN => Plan::read(&args)?.run(),
        fields::IDLE => idle::main(&args),
        other => Err(bench_runner::unknown("mode", other)),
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
    contention_block: u64,
    poll_interval: Duration,
    channel_capacity: usize,
    ack_timeout: Duration,
    run: usize,
}

impl Plan {
    fn read(args: &Args) -> Result<Self, String> {
        let candidates = args.list(fields::CANDIDATES)?;
        if let Some(unknown) = candidates
            .iter()
            .find(|c| !candidates::CANDIDATES.contains(&c.as_str()))
        {
            return Err(bench_runner::unknown(fields::CANDIDATE, unknown));
        }
        let loads = args.list(fields::LOADS)?;
        if loads
            .iter()
            .any(|l| l != fields::IDLE && l != fields::SATURATED)
        {
            return Err("--loads: idle, saturated".into());
        }
        Ok(Self {
            output: args.text(fields::OUTPUT)?.to_owned(),
            candidates,
            rates: args.values(fields::RATES)?,
            wakes: args.value(fields::WAKES)?,
            warmup: args.value(fields::WARMUP)?,
            loads,
            load_threads: args.value(fields::LOAD_THREADS_OPTION)?,
            waker_class: args.text(fields::WAKER_CLASS_OPTION)?.to_owned(),
            endpoint_class: args.text(fields::ENDPOINT_CLASS_OPTION)?.to_owned(),
            contention_threads: args.value(fields::CONTENTION_THREADS)?,
            contention_calls: args.value(fields::CONTENTION_CALLS)?,
            contention_block: args.value::<u64>(fields::CONTENTION_BLOCK)?.max(1),
            poll_interval: Duration::from_micros(args.value(fields::POLL_INTERVAL_US)?),
            channel_capacity: args.value(fields::CHANNEL_CAPACITY)?,
            ack_timeout: Duration::from_millis(args.value(fields::ACK_TIMEOUT_MS)?),
            run: args.value(fields::RUN)?,
        })
    }

    fn receiving(&self, capacity: u64) -> wake::Receiving {
        wake::Receiving {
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
            let threads = if load == fields::SATURATED {
                Some(Load::start(self.load_threads)?)
            } else {
                None
            };
            // The first error ends the block: the load is stopped, then the error given.
            let measured = candidates.iter().try_for_each(|candidate| {
                for &rate in &self.rates {
                    series.push(self.paced(load, candidate, rate)?);
                }
                Ok::<(), String>(())
            });
            if let Some(threads) = threads {
                threads.stop()?;
            }
            measured?;
        }
        if self.contention_threads > 0 && self.contention_calls > 0 {
            for candidate in candidates.iter().filter(|c| *c != fields::T_WORD) {
                series.push(self.contention(candidate)?);
            }
        }
        bench_runner::write_json(
            std::path::Path::new(&self.output),
            &json!({
                fields::DESCRIBE: prep_commandes_probe::describe(),
                fields::SERIES: series.iter().map(Series::to_json).collect::<Vec<_>>(),
            }),
        )
    }

    /// Waits until the receiver has seen wake `number`: false past the timeout; an error as
    /// soon as the receiver has ended (its own error is given by [`wake::finish`]).
    fn wait_seen(
        &self,
        shared: &Shared,
        receiver: &JoinHandle<Result<Seen, String>>,
        number: u64,
    ) -> Result<bool, String> {
        let start = Instant::now();
        while shared.seen() < number {
            if receiver.is_finished() {
                return Err(format!("the receiver ended before wake {number}"));
            }
            if start.elapsed() > self.ack_timeout {
                return Ok(false);
            }
            thread::sleep(SEEN_LOOK);
        }
        Ok(true)
    }

    /// The wakes of one candidate at one rate, from a waker thread in the frame's class.
    fn paced(&self, load: &str, candidate: &str, rate: u64) -> Result<Series, String> {
        let shared = Shared::new();
        let started = wake::start(candidate, &shared, &self.receiving(self.wakes))?;
        let outcome = thread::scope(|scope| {
            scope
                .spawn(|| self.wake_paced(&shared, &started, rate))
                .join()
        });
        // The receiver's error first: it is the cause when the waker saw it end.
        let seen = wake::finish(started, &shared)?;
        let paced = outcome.map_err(|_| "the waker panicked".to_owned())??;
        let mut series = Series::new(series_ids::paced(load, candidate, rate))
            .info(fields::CANDIDATE, json!(candidate))
            .info(fields::LOAD, json!(load))
            .info(
                fields::LOAD_THREADS,
                json!(if load == fields::SATURATED {
                    self.load_threads
                } else {
                    0
                }),
            )
            .info(fields::RATE_HZ, json!(rate))
            .info(fields::WAKER_CLASS, paced.class)
            .info(fields::RECEIVER_CLASS, seen.class)
            .samples(fields::CALL_NS, &paced.costs)
            .samples(fields::LATENCY_NS, &seen.latencies)
            .counter(fields::WAKES, self.wakes)
            .counter(fields::LATE_WAKES, paced.late)
            .counter(fields::UNSEEN_WAKES, paced.unseen)
            .counter(fields::REFUSED_WAKES, paced.refused)
            .counter("empty_returns", seen.empty);
        if let Some(counted) = paced.counted {
            series = with_allocations(series, counted).counter("counted_wakes", self.wakes);
        }
        Ok(series)
    }

    /// The waker's side of a paced series: one wake per slot of `1 / rate`; the warm-up wakes
    /// first, neither timed nor counted.
    fn wake_paced(&self, shared: &Shared, started: &Started, rate: u64) -> Result<Paced, String> {
        let class = set_class(&self.waker_class)?;
        let mut costs = Vec::with_capacity(usize::try_from(self.wakes).unwrap_or(0));
        let (mut late, mut unseen, mut refused) = (0u64, 0u64, 0u64);
        let mut before = None;
        let total = self.wakes + self.warmup;
        let period = whole_nanos(Duration::from_secs(1)) / rate.max(1);
        let slot_time = |start: Instant, slot: u64| start + Duration::from_nanos(period * slot);
        shared.wait_ready(&started.thread, self.ack_timeout)?;
        let start = Instant::now();
        let sleep_to = |slot: u64| {
            thread::sleep(slot_time(start, slot).saturating_duration_since(Instant::now()));
        };
        let mut slot = 0u64;
        let issue_alone = started.waker.is_issue_alone();
        for number in 1..=total {
            let timed = number > self.warmup;
            // Counted from the first timed wake: the warm-up wakes take what a first use
            // allocates.
            if number == self.warmup + 1 {
                before = allocations();
            }
            // A boundary passed before the waker reaches it (the previous wake's call, or the
            // sleep, overran it) is skipped: the wake goes to the next one, late.
            let (ahead, missed) = slot_ahead(slot + 1, whole_nanos(start.elapsed()), period);
            slot = ahead;
            let mut is_late = missed;
            sleep_to(slot);
            // At the boundary, the previous wake not yet seen: the waker waits for it (the
            // only wait of the loop that looks again and again), then sends this wake, late,
            // at the next boundary instead of past this one unseen.
            if shared.seen() < number - 1 {
                if !self.wait_seen(shared, &started.thread, number - 1)? {
                    unseen += u64::from(number - 1 > self.warmup);
                }
                is_late = true;
                slot = slot_ahead(slot, whole_nanos(start.elapsed()), period).0;
                sleep_to(slot);
            }
            late += u64::from(timed && is_late);
            // Chosen before any clock is read: the timed region holds the call alone, or for T,
            // which has no call, the issue that is all its waker does.
            let (given, cost) = if issue_alone {
                issue_timed(|at| shared.issue(number, at))
            } else {
                issue_then_call(|at| shared.issue(number, at), || started.waker.wake())
            };
            if timed {
                costs.push(cost);
                refused += u64::from(!given);
            }
        }
        if !self.wait_seen(shared, &started.thread, total)? {
            unseen += 1;
        }
        let after = allocations();
        Ok(Paced {
            costs,
            late,
            unseen,
            refused,
            counted: before.zip(after),
            class,
        })
    }

    /// Several wakers call the candidate at once, on one receiver: what a call costs when they
    /// contend. Each waker makes its warm-up calls first, untimed; then its calls in blocks
    /// timed whole (a block of calls lasts many steps of the clock, where one call may last
    /// less than one), the blocks where every call was given apart from those with a refusal.
    fn contention(&self, candidate: &str) -> Result<Series, String> {
        let shared = Shared::new();
        let started = wake::start(candidate, &shared, &self.receiving(0))?;
        let blocks = self.contention_calls.div_ceil(self.contention_block);
        let block = self.contention_block;
        let ready = shared.wait_ready(&started.thread, self.ack_timeout);
        // Every waker and this thread: the allocations are read between the barriers, once
        // every waker has made its buffers and its warm-up calls, and once every call is made.
        let barrier = Barrier::new(self.contention_threads + 1);
        let measured = ready.map(|()| {
            thread::scope(|scope| {
                let workers: Vec<_> = (0..self.contention_threads)
                    .map(|_| {
                        let (waker, barrier) = (&started.waker, &barrier);
                        scope.spawn(move || -> Result<Contended, String> {
                            let posed = set_class(&self.waker_class);
                            let capacity = usize::try_from(blocks).unwrap_or(0);
                            let mut given = Vec::with_capacity(capacity);
                            let mut mixed = Vec::with_capacity(capacity);
                            let mut refused = 0u64;
                            for _ in 0..self.warmup {
                                waker.wake();
                            }
                            barrier.wait();
                            barrier.wait();
                            for _ in 0..blocks {
                                let begin = Instant::now();
                                let mut no = 0u64;
                                for _ in 0..block {
                                    no += u64::from(!waker.wake());
                                }
                                let ns = whole_nanos(begin.elapsed());
                                if no == 0 {
                                    given.push(ns);
                                } else {
                                    mixed.push(ns);
                                }
                                refused += no;
                            }
                            barrier.wait();
                            Ok(Contended {
                                given,
                                mixed,
                                refused,
                                class: posed?,
                            })
                        })
                    })
                    .collect();
                barrier.wait();
                let before = allocations();
                barrier.wait();
                barrier.wait();
                let after = allocations();
                let outcomes: Vec<_> = workers.into_iter().map(|w| w.join()).collect();
                (before.zip(after), outcomes)
            })
        });
        let seen = wake::finish(started, &shared)?;
        let (counted, outcomes) = measured?;
        let (mut given, mut mixed, mut refused, mut classes) =
            (Vec::new(), Vec::new(), 0, Vec::new());
        for outcome in outcomes {
            let one = outcome.map_err(|_| "a waker panicked")??;
            given.extend(one.given);
            mixed.extend(one.mixed);
            refused += one.refused;
            classes.push(one.class);
        }
        let mut series = Series::new(series_ids::contention(candidate, self.contention_threads))
            .info(fields::CANDIDATE, json!(candidate))
            .info("threads", json!(self.contention_threads))
            .info(fields::CALLS_PER_BLOCK, json!(block))
            .info("waker_classes", json!(classes))
            .info(fields::RECEIVER_CLASS, seen.class)
            .samples(fields::BLOCK_NS, &given)
            .samples(fields::REFUSED_BLOCK_NS, &mixed)
            .counter("calls", blocks * block * self.contention_threads as u64)
            .counter(fields::REFUSED_WAKES, refused);
        if let Some(counted) = counted {
            series = with_allocations(series, counted);
        }
        Ok(series)
    }
}

/// What the waker of a paced series measured.
struct Paced {
    /// The cost of each timed call, in ns.
    costs: Vec<u64>,
    /// Timed wakes whose slot had passed, or whose slot found the previous wake unseen: sent
    /// at the next one.
    late: u64,
    /// Timed wakes the receiver had not seen within the timeout.
    unseen: u64,
    /// Timed wakes the candidate refused.
    refused: u64,
    /// The allocations before the first timed wake and after the last.
    counted: Option<(Allocations, Allocations)>,
    /// The waker's class, as `gdt-cpus` says it applied it.
    class: Value,
}

/// What one waker of a contention series measured.
struct Contended {
    /// The blocks where every call was given, in ns.
    given: Vec<u64>,
    /// The blocks with a refused call, in ns.
    mixed: Vec<u64>,
    /// Calls refused.
    refused: u64,
    /// The waker's class, as `gdt-cpus` says it applied it.
    class: Value,
}

/// One wake from the waker's side: the clock read and the wake issued (its time and number
/// written for the receiver, whose latency starts there), then the candidate's call timed
/// alone, the issue left out. Whether the call gave the wake, and its cost in ns.
#[inline]
fn issue_then_call(issue: impl FnOnce(Instant), call: impl FnOnce() -> bool) -> (bool, u64) {
    issue(Instant::now());
    let begin = Instant::now();
    let given = call();
    (given, whole_nanos(begin.elapsed()))
}

/// One wake of T, which has no call: its issue (the time and the number written for the
/// receiver) is all its waker does, and is timed as its call. The clock read that begins it is
/// the time issued, where the latency starts.
#[inline]
fn issue_timed(issue: impl FnOnce(Instant)) -> (bool, u64) {
    let begin = Instant::now();
    issue(begin);
    (true, whole_nanos(begin.elapsed()))
}

/// The slot a wake goes to, `elapsed` ns after the first boundary's origin, slots `period` ns
/// apart: `slot` while its boundary is still ahead; otherwise the first boundary after
/// `elapsed`, and true (the wake is late).
fn slot_ahead(slot: u64, elapsed: u64, period: u64) -> (u64, bool) {
    if period.saturating_mul(slot) > elapsed {
        (slot, false)
    } else {
        (elapsed / period.max(1) + 1, true)
    }
}

/// The series with the allocations of the whole process between two reads of the counting
/// allocator.
fn with_allocations(series: Series, (before, after): (Allocations, Allocations)) -> Series {
    let used = after.since(&before);
    series
        .counter(counters::ALLOCATIONS, used.allocations)
        .counter(counters::REALLOCATIONS, used.reallocations)
        .counter(counters::BYTES_ALLOCATED, used.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(candidates: &str, rates: &str) -> Result<Plan, String> {
        let words = [
            "run",
            bench_runner::OUTPUT_OPTION,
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
            "--contention-block",
            "8",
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

    /// Every candidate wakes its receiver: each wake is seen, with a latency, and the stop is
    /// no empty return.
    #[test]
    fn every_candidate_wakes_its_receiver() {
        let plan = plan("A1,B1,C1,C2,C3,T", "2000");
        assert!(plan.is_ok());
        let Ok(plan) = plan else { return };
        for candidate in candidates::CANDIDATES {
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
                assert_eq!(json["counters"]["empty_returns"], 0, "{candidate}");
                let contended = plan.contention(candidate);
                assert!(contended.is_ok(), "{candidate}: {:?}", contended.err());
                let Ok(contended) = contended else { return };
                let json = contended.to_json();
                assert_eq!(json["counters"]["calls"], 2 * 56, "{candidate}");
                let blocks = |m: &str| json["samples"][m].as_array().map_or(0, Vec::len);
                assert_eq!(
                    blocks("block_ns") + blocks("refused_block_ns"),
                    2 * 7,
                    "{candidate}"
                );
            }
        }
    }

    /// The cost of a wake is its call alone: an issue that lasts 20 ms is not in it, and the
    /// time issued (where the latency starts) is read before the call.
    #[test]
    fn the_cost_is_the_call_alone() {
        let mut issued_at = None;
        let mut called_at = None;
        let (given, cost) = issue_then_call(
            |at| {
                issued_at = Some(at);
                thread::sleep(Duration::from_millis(20));
            },
            || {
                called_at = Some(Instant::now());
                true
            },
        );
        assert!(given);
        assert!(cost < whole_nanos(Duration::from_millis(10)), "{cost} ns");
        assert!(issued_at.zip(called_at).is_some_and(|(i, c)| i <= c));
    }

    /// T has no call: its issue is what its cost times (an issue of 20 ms is in it), from the
    /// time issued; every other candidate has a call, timed alone.
    #[test]
    fn the_cost_of_t_is_its_issue() {
        let mut issued_at = None;
        let before = Instant::now();
        let (given, cost) = issue_timed(|at| {
            issued_at = Some(at);
            thread::sleep(Duration::from_millis(20));
        });
        assert!(given);
        assert!(cost >= whole_nanos(Duration::from_millis(20)), "{cost} ns");
        assert!(issued_at.is_some_and(|at| at >= before));
        assert!(wake::Waker::Poll.is_issue_alone());
        assert!(!wake::Waker::Unpark(thread::current()).is_issue_alone());
    }

    /// A boundary still ahead keeps its slot; one reached or passed sends the wake, late, to
    /// the first boundary after the time read.
    #[test]
    fn a_passed_boundary_sends_the_wake_late_to_the_next() {
        assert_eq!(slot_ahead(3, 2_999, 1_000), (3, false));
        assert_eq!(slot_ahead(3, 3_000, 1_000), (4, true));
        assert_eq!(slot_ahead(3, 5_400, 1_000), (6, true));
        assert_eq!(slot_ahead(1, 0, 1_000), (1, false));
    }

    /// A receiver that ends before it is set up stops the series at once, with an error.
    #[test]
    fn a_receiver_that_ends_stops_the_series() {
        let shared = Shared::new();
        let thread = thread::spawn(|| Err::<Seen, String>("broken".into()));
        while !thread.is_finished() {
            thread::sleep(SEEN_LOOK);
        }
        assert!(shared.wait_ready(&thread, Duration::from_secs(60)).is_err());
        let plan = plan("A1", "100");
        assert!(plan.is_ok());
        let Ok(plan) = plan else { return };
        assert!(plan.wait_seen(&shared, &thread, 1).is_err());
    }
}
