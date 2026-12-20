//! Part B: what waking a sleeping thread costs, on the waker's side and until the woken
//! thread runs; and B4, the calibration of a wake that the design does at start-up.
//!
//! Every candidate has a safe interface:
//! - `std-park`: `std::thread::park` and `Thread::unpark`;
//! - `parker`: `crossbeam_utils::sync::Parker` (a lock and a condition variable: the negative
//!   witness);
//! - `spin`: a pure busy wait on an atomic value with `std::hint::spin_loop` (the floor, at a
//!   full core).
//!
//! The sleeper says it is about to sleep, then sleeps; the waker sees it, waits the asked
//! time (asleep that long), then reads the clock, wakes it and reads the clock again (the
//! cost of the call); the sleeper reads the clock as soon as it runs (the latency, on the
//! one clock of the process). The waker waits the last part of the asked time spinning, so
//! that it is running, not waking itself, when it wakes the other. The cases and the bursts
//! run in an order drawn from the seed the bench's command gives.

use crate::fields;
use crate::placement::{CHAIN_ADDEND, CHAIN_MULTIPLIER, CHAIN_START, chain};
use crate::platform::{self, Class};
use crate::stats::{allocations, clock_overhead, now_ns, summary, summary_u64, to_u64};
use bench_runner::SplitMix64;
use bench_runner::arguments::Args;
use bench_runner::{MEDIAN, P90, quantile};
use crossbeam_utils::sync::{Parker, Unparker};
use serde_json::{Value, json};
use std::hint::spin_loop;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::Thread;
use std::time::{Duration, Instant};

/// The class pairs of the demand: waker, then sleeper. Frame: interactive; service: utility.
const PAIRS: [(&str, Class, Class); 3] = [
    (fields::FRAME_FRAME, Class::Interactive, Class::Interactive),
    (fields::FRAME_SERVICE, Class::Interactive, Class::Utility),
    (fields::SERVICE_FRAME, Class::Utility, Class::Interactive),
];

const PRIMITIVES: [&str; 3] = [fields::STD_PARK, fields::PARKER, fields::SPIN];

/// The two ways of waking several sleepers: by name, and whether each sleeper wakes the next.
const POLICIES: [(&str, bool); 2] = [(fields::BURST, false), (fields::CHAIN, true)];

/// How the sleeper sleeps and the waker wakes it.
enum Sleep {
    Park,
    Parker(Parker),
    Spin,
}

/// How the waker reaches the sleeper.
enum Wake {
    Thread(Thread),
    Parker(Unparker),
    Nothing,
}

impl Wake {
    fn wake(&self) {
        match self {
            Wake::Thread(t) => t.unpark(),
            Wake::Parker(u) => u.unpark(),
            Wake::Nothing => {}
        }
    }
}

/// The meeting point of one sleeper and its waker: round numbers and the wake time.
#[derive(Default)]
struct Slot {
    asleep: AtomicU64,
    go: AtomicU64,
    woke_ns: AtomicU64,
    done: AtomicU64,
}

impl Slot {
    fn sleep_until_go(&self, round: u64, how: &Sleep) {
        self.asleep.store(round, Ordering::Release);
        match how {
            Sleep::Park => {
                while self.go.load(Ordering::Acquire) < round {
                    std::thread::park();
                }
            }
            Sleep::Parker(parker) => {
                while self.go.load(Ordering::Acquire) < round {
                    parker.park();
                }
            }
            Sleep::Spin => {
                while self.go.load(Ordering::Acquire) < round {
                    spin_loop();
                }
            }
        }
        self.woke_ns.store(now_ns(), Ordering::Release);
    }
}

fn spin_until(value: &AtomicU64, round: u64) {
    while value.load(Ordering::Acquire) < round {
        spin_loop();
    }
}

/// The value of `cell` once another thread has set it, spinning until then.
fn spin_get<T>(cell: &OnceLock<T>) -> &T {
    loop {
        if let Some(value) = cell.get() {
            return value;
        }
        spin_loop();
    }
}

/// Waits `asleep` from `since`: sleeping all but the last `spin_tail`, spinning that.
fn wait_from(since: Instant, asleep: Duration, spin_tail: Duration) {
    if asleep > spin_tail {
        std::thread::sleep(asleep - spin_tail);
    }
    while since.elapsed() < asleep {
        spin_loop();
    }
}

pub fn run(args: &Args) -> Result<Value, String> {
    let primitives: Vec<String> = args.values(fields::PRIMITIVES)?;
    let pairs: Vec<String> = args.values(fields::PAIRS)?;
    let sleeps_us: Vec<u64> = args.values(fields::SLEEPS_US)?;
    let wakes: Vec<u64> = args.values(fields::WAKES)?;
    let warmups: Vec<u64> = args.values(fields::WARMUP_WAKES)?;
    if sleeps_us.len() != wakes.len() || warmups.len() != wakes.len() {
        return Err("--sleeps-us, --wakes and --warmup-wakes must have as many items".into());
    }
    if warmups.contains(&0) {
        return Err("--warmup-wakes: at least one wake of warm-up each".into());
    }
    let spin_tail = Duration::from_micros(args.value(fields::WAKER_SPIN_US)?);
    let burst_sizes: Vec<usize> = args.values(fields::BURST_SIZES)?;
    let burst_rounds: u64 = args.value(fields::BURST_ROUNDS)?;
    let burst_sleep = Duration::from_micros(args.value(fields::BURST_SLEEP_US)?);
    let burst_warmup: u64 = args.value(fields::BURST_WARMUP_ROUNDS)?;
    if burst_warmup == 0 {
        return Err("--burst-warmup-rounds: at least one".into());
    }
    for p in &primitives {
        if !PRIMITIVES.contains(&p.as_str()) {
            return Err(bench_runner::unknown(fields::PRIMITIVE, p));
        }
    }
    let chosen_pairs = pairs
        .iter()
        .map(|name| {
            PAIRS
                .iter()
                .find(|(n, _, _)| n == name)
                .copied()
                .ok_or_else(|| bench_runner::unknown(fields::PAIR, name))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let seed: u64 = args.value(fields::SEED)?;

    // Every pair at every sleep with every primitive, then every burst, each in the order
    // drawn from the seed.
    let mut series = Vec::new();
    for pair in &chosen_pairs {
        for ((&sleep_us, &count), &warmup) in sleeps_us.iter().zip(&wakes).zip(&warmups) {
            for primitive in &primitives {
                series.push((pair, (sleep_us, count, warmup), primitive));
            }
        }
    }
    SplitMix64::new(seed).shuffle(&mut series);
    let mut cases = Vec::new();
    for (&(pair, waker_class, sleeper_class), (sleep_us, count, warmup), primitive) in series {
        let asleep = Duration::from_micros(sleep_us);
        let case = one_pair(
            primitive,
            (waker_class, sleeper_class),
            asleep,
            warmup,
            count,
            spin_tail,
        );
        cases.push(json!({
            fields::PRIMITIVE: primitive,
            fields::PAIR: pair,
            fields::ASLEEP_US: sleep_us,
            "warmup_wakes": warmup,
            fields::WAKES: count,
            fields::RESULT: case,
        }));
    }
    let mut runs: Vec<(usize, (&str, bool))> = burst_sizes
        .iter()
        .flat_map(|&k| POLICIES.into_iter().map(move |policy| (k, policy)))
        .collect();
    SplitMix64::new(seed).shuffle(&mut runs);
    let mut bursts = Vec::new();
    for (k, (policy, chained)) in runs {
        let result = burst(
            k,
            chained,
            burst_sleep,
            burst_warmup,
            burst_rounds,
            spin_tail,
        );
        bursts.push(json!({
            fields::PRIMITIVE: fields::STD_PARK,
            fields::SLEEPERS: k,
            fields::POLICY: policy,
            fields::ASLEEP_US: to_u64(burst_sleep.as_micros()),
            "warmup_rounds": burst_warmup,
            "rounds": burst_rounds,
            fields::RESULT: result,
        }));
    }
    Ok(json!({
        "waker_spin_tail_us": to_u64(spin_tail.as_micros()),
        "clock_overhead_ns": clock_overhead(),
        fields::ORDER_SEED: seed,
        fields::ORDER: "the cases, then the bursts, in the order they ran (drawn from the seed)",
        fields::CASES: cases,
        fields::BURSTS: bursts,
    }))
}

/// One waker, one sleeper: `warmup` wakes not kept, then `count` kept.
fn one_pair(
    primitive: &str,
    (waker_class, sleeper_class): (Class, Class),
    asleep: Duration,
    warmup: u64,
    count: u64,
    spin_tail: Duration,
) -> Value {
    let slot = Slot::default();
    // Set by the waker once it has counted the allocations: the sleeper reads its class
    // again only then, so that nothing it allocates falls in the counted window.
    let counted = AtomicBool::new(false);
    let total = warmup + count;
    let (sleep, parker_waker) = match primitive {
        fields::PARKER => {
            let parker = Parker::new();
            let unparker = parker.unparker().clone();
            (Sleep::Parker(parker), Some(unparker))
        }
        fields::SPIN => (Sleep::Spin, None),
        _ => (Sleep::Park, None),
    };
    std::thread::scope(|scope| {
        let (slot, counted) = (&slot, &counted);
        let sleeper = scope.spawn(move || {
            let posed = platform::pose(sleeper_class);
            let read = bench_runner::thread_class();
            for round in 1..=total {
                slot.sleep_until_go(round, &sleep);
                slot.done.store(round, Ordering::Release);
            }
            while !counted.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            json!({ fields::POSED: posed, "class_read": [read, bench_runner::thread_class()] })
        });
        let wake = match (primitive, parker_waker) {
            (fields::SPIN, _) => Wake::Nothing,
            (_, Some(unparker)) => Wake::Parker(unparker),
            _ => Wake::Thread(sleeper.thread().clone()),
        };
        let waker = scope.spawn(move || {
            let posed = platform::pose(waker_class);
            let read = bench_runner::thread_class();
            let capacity = usize::try_from(count).unwrap_or(0);
            let (mut calls, mut latencies) =
                (Vec::with_capacity(capacity), Vec::with_capacity(capacity));
            let mut allocations_kept = 0;
            for round in 1..=total {
                if round == warmup + 1 {
                    allocations_kept = allocations();
                }
                spin_until(&slot.asleep, round);
                wait_from(Instant::now(), asleep, spin_tail);
                let start = now_ns();
                slot.go.store(round, Ordering::Release);
                wake.wake();
                let called = now_ns();
                spin_until(&slot.done, round);
                if round > warmup {
                    calls.push(called - start);
                    latencies.push(slot.woke_ns.load(Ordering::Acquire).saturating_sub(start));
                }
            }
            let allocated = allocations() - allocations_kept;
            counted.store(true, Ordering::Release);
            json!({
                fields::POSED: posed,
                "class_read": [read, bench_runner::thread_class()],
                fields::CALL_NS: summary_u64(&calls),
                fields::LATENCY_NS: summary_u64(&latencies),
                fields::ALLOCATIONS_PER_WAKE: allocated as f64 / count.max(1) as f64,
            })
        });
        let sleeper = sleeper.join().unwrap_or(Value::Null);
        let mut waker = waker.join().unwrap_or(Value::Null);
        // A thread lost (it panicked, in a build that unwinds: the release build aborts) gave no
        // pose back: it counts as a failure.
        waker[fields::POSE_FAILURES] = json!(platform::pose_failures([
            &waker[fields::POSED],
            &sleeper[fields::POSED]
        ]));
        waker["sleeper"] = sleeper;
        waker
    })
}

/// One waker, `k` sleepers, all interactive, with `std::thread::park`: woken all at once by
/// the waker (`burst`), or the first by the waker and each by the one before (`chain`). The
/// time kept is from the waker's first call until the last sleeper runs.
fn burst(
    k: usize,
    chain: bool,
    asleep: Duration,
    warmup: u64,
    rounds: u64,
    spin_tail: Duration,
) -> Value {
    let slots: Vec<Slot> = (0..k).map(|_| Slot::default()).collect();
    let threads: OnceLock<Vec<Thread>> = OnceLock::new();
    let total = warmup + rounds;
    std::thread::scope(|scope| {
        let (slots, threads) = (&slots, &threads);
        let handles: Vec<_> = (0..k)
            .map(|i| {
                scope.spawn(move || {
                    let posed = platform::pose(Class::Interactive);
                    let read = bench_runner::thread_class();
                    let all = spin_get(threads);
                    for round in 1..=total {
                        slots[i].sleep_until_go(round, &Sleep::Park);
                        if chain && i + 1 < k {
                            slots[i + 1].go.store(round, Ordering::Release);
                            all[i + 1].unpark();
                        }
                        slots[i].done.store(round, Ordering::Release);
                    }
                    (read, posed)
                })
            })
            .collect();
        let _set = threads.set(handles.iter().map(|h| h.thread().clone()).collect());
        let waker = scope.spawn(move || {
            let posed = platform::pose(Class::Interactive);
            let all = threads.get().map_or(&[][..], Vec::as_slice);
            let capacity = usize::try_from(rounds).unwrap_or(0);
            let (mut calls, mut all_running) =
                (Vec::with_capacity(capacity), Vec::with_capacity(capacity));
            let mut allocations_kept = 0;
            for round in 1..=total {
                if round == warmup + 1 {
                    allocations_kept = allocations();
                }
                for slot in slots {
                    spin_until(&slot.asleep, round);
                }
                wait_from(Instant::now(), asleep, spin_tail);
                let start = now_ns();
                if chain {
                    slots[0].go.store(round, Ordering::Release);
                    all[0].unpark();
                } else {
                    for (slot, thread) in slots.iter().zip(all) {
                        slot.go.store(round, Ordering::Release);
                        thread.unpark();
                    }
                }
                let called = now_ns();
                for slot in slots {
                    spin_until(&slot.done, round);
                }
                if round > warmup {
                    let last = slots
                        .iter()
                        .map(|s| s.woke_ns.load(Ordering::Acquire))
                        .max()
                        .unwrap_or(start);
                    calls.push(called - start);
                    all_running.push(last.saturating_sub(start));
                }
            }
            let allocated = allocations() - allocations_kept;
            json!({
                "waker_calls_ns": summary_u64(&calls),
                fields::ALL_RUNNING_NS: summary_u64(&all_running),
                "allocations_per_round": allocated as f64 / rounds.max(1) as f64,
                "waker_class_read": bench_runner::thread_class(),
                "waker_posed": posed,
            })
        });
        let (classes, posed): (Vec<&str>, Vec<Value>) = handles
            .into_iter()
            .map(|h| h.join().unwrap_or(("?", Value::Null)))
            .unzip();
        let mut result = waker.join().unwrap_or(Value::Null);
        // A thread lost (it panicked, in a build that unwinds: the release build aborts) gave no
        // pose back: it counts as a failure.
        result[fields::POSE_FAILURES] = json!(platform::pose_failures(
            posed.iter().chain([&result["waker_posed"]])
        ));
        result["sleeper_classes_read"] = json!(classes);
        result
    })
}

/// B4, one start of the process: two fresh interactive threads wake each other by
/// `park`/`unpark`, for one count of round trips; the value the design would keep. One count per
/// launch: the design calibrates once, at its start, in a fresh process; a second count in the
/// same process would run warm, after the first. The bench's command launches one process per
/// count of round trips of a start.
pub fn calibrate(args: &Args) -> Result<Value, String> {
    let round_trips: u64 = args.value(fields::ROUND_TRIPS_OPTION)?;
    let spread_factor: f64 = args.value(fields::SPREAD_FACTOR)?;
    let fallback_percentile: f64 = args.value(fields::FALLBACK_PERCENTILE)?;
    let frame_rate: f64 = args.value(fields::FRAME_RATE)?;
    let denominator: f64 = args.value(crate::probe_options::SPIN_FRACTION_DENOMINATOR)?;
    let cap_ns = 1e9 / frame_rate / denominator;
    // The method: back to back (the design's today), or each wake after the sleeper has slept a
    // short time (`asleep-us`, the waker spinning its last `waker-spin-us` as in part B).
    let asleep_us: u64 = args.value(fields::ASLEEP_US_OPTION)?;
    let spin_tail = Duration::from_micros(args.value(fields::WAKER_SPIN_US)?);
    let asleep = (asleep_us > 0).then(|| (Duration::from_micros(asleep_us), spin_tail));
    let method = if asleep.is_some() {
        fields::AFTER_A_SHORT_SLEEP
    } else {
        fields::BACK_TO_BACK
    };
    let started = Instant::now();
    let (wakes, pose_failures) = ping_pong(round_trips, asleep);
    let duration_ms = started.elapsed().as_secs_f64() * 1e3;
    let mut as_real: Vec<f64> = wakes.iter().map(|w| *w as f64).collect();
    // Sorts `as_real`, which the quantiles below read.
    let figures = summary(&mut as_real);
    let median = quantile(&as_real, MEDIAN);
    let p90 = quantile(&as_real, P90);
    let fallback = quantile(&as_real, fallback_percentile / 100.0);
    let used_fallback = p90 > spread_factor * median;
    let value = if used_fallback { fallback } else { median };
    Ok(json!({
        fields::PROCESS: std::process::id(),
        fields::POSE_FAILURES: pose_failures,
        "spread_factor": spread_factor,
        "fallback_percentile": fallback_percentile,
        "frame_rate": frame_rate,
        "spin_fraction_denominator": denominator,
        fields::CALIBRATIONS: [{
            fields::METHOD: method,
            fields::ASLEEP_US: asleep_us,
            fields::ROUND_TRIPS: round_trips,
            fields::DURATION_MS: duration_ms,
            "wake_latency_ns": figures,
            "median_ns": median,
            "p90_ns": p90,
            fields::FALLBACK_PERCENTILE_NS: fallback,
            fields::USED_FALLBACK: used_fallback,
            fields::VALUE_NS: value,
            fields::CAP_NS: cap_ns,
            "capped_value_ns": value.min(cap_ns),
        }],
    }))
}

/// Two fresh interactive threads, `round_trips` round trips: the latency of each wake, and the
/// threads whose pose failed (a thread lost counts as one). With `asleep` (a time and the
/// waker's spinning tail), the first thread waits that time before each of its sends, the other
/// asleep meanwhile, and only the wakes of the other count: each after a short sleep.
fn ping_pong(round_trips: u64, asleep: Option<(Duration, Duration)>) -> (Vec<u64>, usize) {
    let sequence = AtomicU64::new(0);
    let sent = AtomicU64::new(0);
    let players: [OnceLock<Thread>; 2] = [OnceLock::new(), OnceLock::new()];
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|me| {
                let (sequence, sent, players) = (&sequence, &sent, &players);
                scope.spawn(move || {
                    let posed = platform::pose(Class::Interactive);
                    let _set = players[me].set(std::thread::current());
                    let other = spin_get(&players[1 - me]);
                    let mut latencies =
                        Vec::with_capacity(usize::try_from(round_trips).unwrap_or(0));
                    let receive = |number: u64, latencies: &mut Vec<u64>| {
                        while sequence.load(Ordering::Acquire) < number {
                            std::thread::park();
                        }
                        latencies.push(now_ns().saturating_sub(sent.load(Ordering::Acquire)));
                    };
                    let send = |number: u64| {
                        sent.store(now_ns(), Ordering::Release);
                        sequence.store(number, Ordering::Release);
                        other.unpark();
                    };
                    for step in 0..round_trips {
                        if me == 1 {
                            receive(2 * step + 1, &mut latencies);
                            send(2 * step + 2);
                        } else {
                            if let Some((time, tail)) = asleep {
                                wait_from(Instant::now(), time, tail);
                            }
                            send(2 * step + 1);
                            receive(2 * step + 2, &mut latencies);
                        }
                    }
                    // After a short sleep, only the other thread's wakes count.
                    if asleep.is_some() && me == 0 {
                        latencies.clear();
                    }
                    (latencies, posed)
                })
            })
            .collect();
        let mut all = Vec::new();
        let mut poses = Vec::new();
        for handle in handles {
            let (latencies, posed) = handle.join().unwrap_or_default();
            all.extend(latencies);
            poses.push(posed);
        }
        (all, platform::pose_failures(&poses))
    })
}

/// The steps of the chain between two reads of the clock in the load of B4. Part of the load's
/// definition, not a setting (README.md, « Ce qui n'est pas un réglage »).
const BURN_STEPS: u64 = 1024;

/// A load on the machine: `threads` threads of no class asked that run the chain kernel of part
/// A, `BURN_STEPS` steps at a time, while `going` says so. The load of B4 and of the speed probe.
/// Each thread counts itself in `started` as it begins; a caller that waits for them waits with
/// [`until_started`].
pub fn load(threads: usize, started: &AtomicUsize, going: &(dyn Fn() -> bool + Sync)) {
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(move || {
                started.fetch_add(1, Ordering::AcqRel);
                let mut x = std::hint::black_box(CHAIN_START);
                while going() {
                    x = std::hint::black_box(chain(x, CHAIN_MULTIPLIER, CHAIN_ADDEND, BURN_STEPS));
                }
            });
        }
    });
}

/// Waits for the `threads` threads of the load that `loading` runs to count themselves in
/// `started`; false when the load ended first (it could not start its threads, or panicked): the
/// count would never be reached.
pub fn until_started(
    threads: usize,
    started: &AtomicUsize,
    loading: &std::thread::ScopedJoinHandle<'_, ()>,
) -> bool {
    loop {
        let reached = reached(
            threads,
            || started.load(Ordering::Acquire),
            || loading.is_finished(),
        );
        if let Some(reached) = reached {
            return reached;
        }
        std::thread::yield_now();
    }
}

/// One look of [`until_started`]: whether the `threads` threads are all in `count`, or never will
/// be, the load `ended`; `None` while neither is known.
fn reached(
    threads: usize,
    mut count: impl FnMut() -> usize,
    ended: impl FnOnce() -> bool,
) -> Option<bool> {
    if count() >= threads {
        Some(true)
    } else if ended() {
        // Read again: the last threads may have counted themselves since the line above.
        Some(count() >= threads)
    } else {
        None
    }
}

/// The load of B4 on a busy machine, for `seconds` (the bench's command stops it sooner).
pub fn burn(args: &Args) -> Result<Value, String> {
    let threads: usize = args.value(fields::THREADS)?;
    let seconds: u64 = args.value(fields::SECONDS)?;
    let until = Duration::from_secs(seconds);
    let start = Instant::now();
    load(threads, &AtomicUsize::new(0), &|| start.elapsed() < until);
    Ok(
        json!({ fields::THREADS: threads, fields::SECONDS: seconds, "steps_between_clock_reads": BURN_STEPS }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Threads that count themselves between the count and the look at the end of the load are
    /// counted: the load that ended had started them all.
    #[test]
    fn the_last_threads_of_a_load_that_ended_are_counted() {
        let mut counts = [1, 2].into_iter();
        assert_eq!(
            reached(2, || counts.next().unwrap_or(0), || true),
            Some(true)
        );
        assert_eq!(reached(2, || 1, || true), Some(false));
        assert_eq!(reached(2, || 1, || false), None);
        assert_eq!(reached(2, || 2, || false), Some(true));
    }

    #[test]
    fn a_load_that_ended_is_not_waited_for() {
        let started = AtomicUsize::new(0);
        let reached = std::thread::scope(|scope| {
            // A load that ends after one thread of the two waited for.
            let loading = scope.spawn(|| load(1, &started, &|| false));
            until_started(2, &started, &loading)
        });
        assert!(!reached);
        let reached = std::thread::scope(|scope| {
            let loading = scope.spawn(|| load(1, &started, &|| false));
            until_started(1, &started, &loading)
        });
        assert!(reached);
    }

    #[test]
    fn every_primitive_wakes_its_sleeper() {
        for primitive in PRIMITIVES {
            let result = one_pair(
                primitive,
                (Class::Interactive, Class::Interactive),
                Duration::from_micros(50),
                2,
                20,
                Duration::from_micros(1000),
            );
            assert_eq!(result["latency_ns"]["count"], 20, "{primitive}");
            assert_eq!(result["call_ns"]["count"], 20, "{primitive}");
            assert_eq!(result["pose_failures"], 0, "{primitive}");
        }
    }

    #[test]
    fn bursts_wake_every_sleeper_both_ways() {
        for chain in [false, true] {
            let result = burst(
                3,
                chain,
                Duration::from_micros(50),
                2,
                10,
                Duration::from_micros(1000),
            );
            assert_eq!(result["all_running_ns"]["count"], 10);
            assert_eq!(result["pose_failures"], 0);
            assert_eq!(
                result["sleeper_classes_read"].as_array().map(Vec::len),
                Some(3)
            );
        }
    }

    #[test]
    fn a_ping_pong_records_every_wake() {
        let (wakes, pose_failures) = ping_pong(50, None);
        assert_eq!(wakes.len(), 100);
        assert_eq!(pose_failures, 0);
    }

    /// The arguments of a launch of B4 with `round_trips`.
    fn calibrate_with(round_trips: &str) -> Result<Value, String> {
        calibrate_asleep(round_trips, "0")
    }

    /// The same, each wake after `asleep_us` of sleep (0: back to back).
    fn calibrate_asleep(round_trips: &str, asleep_us: &str) -> Result<Value, String> {
        let words: Vec<String> = [
            "calibrate",
            "--round-trips",
            round_trips,
            "--spread-factor",
            "4",
            "--fallback-percentile",
            "10",
            "--frame-rate",
            "120",
            "--spin-fraction-denominator",
            "256",
            "--asleep-us",
            asleep_us,
            "--waker-spin-us",
            "1000",
        ]
        .map(str::to_owned)
        .to_vec();
        let args = Args::parse(words)?;
        let result = calibrate(&args)?;
        args.finish()?;
        Ok(result)
    }

    #[test]
    fn a_calibration_after_a_short_sleep_counts_the_wakes_of_the_sleeper() {
        let (wakes, pose_failures) = ping_pong(
            20,
            Some((Duration::from_micros(50), Duration::from_micros(1000))),
        );
        assert_eq!(wakes.len(), 20);
        assert_eq!(pose_failures, 0);
        // Each of those wakes after the sleeper slept 50 µs: the round trip lasts at least that.
        let one = calibrate_asleep("20", "50");
        let calibration = one
            .map(|r| r["calibrations"][0].clone())
            .unwrap_or_default();
        assert_eq!(calibration["method"], "after-a-short-sleep");
        assert_eq!(calibration["wake_latency_ns"]["count"], 20);
        assert!(
            calibration["duration_ms"]
                .as_f64()
                .is_some_and(|d| d >= 20.0 * 0.05)
        );
    }

    #[test]
    fn a_launch_of_b4_calibrates_one_count_of_round_trips() {
        // Two counts in one launch would run the second warm, after the first: refused.
        assert!(calibrate_with("200,400").is_err());
        let one = calibrate_with("20");
        let calibrations = one.as_ref().map(|r| r["calibrations"].clone());
        assert_eq!(
            calibrations
                .as_ref()
                .ok()
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(1)
        );
        assert_eq!(
            calibrations
                .as_ref()
                .ok()
                .map(|c| c[0]["round_trips"].clone()),
            Some(json!(20))
        );
        assert_eq!(
            one.as_ref().ok().map(|r| r["process"].clone()),
            Some(json!(std::process::id()))
        );
        assert_eq!(one.ok().map(|r| r["pose_failures"].clone()), Some(json!(0)));
    }
}
