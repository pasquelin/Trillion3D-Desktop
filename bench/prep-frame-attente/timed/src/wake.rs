//! Part B: a "conductor" thread waits with no deadline, a "waker" thread (the main thread of
//! this process) wakes it, one wake at a time. Measured: the latency of a wake (from the call
//! that wakes to the conductor running again) and the cost of the call on the waker's side,
//! conductor asleep and conductor awake, waker idle between wakes and waker computing.
//!
//! One wake, in turn: the conductor says it is ready (`ack`); the waker leaves it alone for the
//! settle time (asleep, or computing), then wakes it. Asleep: the conductor is in its wait, the
//! waker writes the time and the wake's number, then calls. Awake: the conductor spins on the
//! wake's number; the waker calls, then writes the number; the conductor then takes what the
//! call left (the token, the message, the flag) without waiting. The mechanisms take turns in
//! rounds shuffled from the seed; each round has a conductor thread of its own.

use crate::fields;
use crate::stats;
use crate::{Line, load};
use bench_runner::NANOS_PER_MICRO;
use bench_runner::whole_nanos;
use bench_runner::{ParamsReader, SplitMix64};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mechanism {
    /// B1: `Thread::unpark`, the conductor in `park`.
    Unpark,
    /// B2: `sync_channel(n)`, `try_send` by the waker, `recv_timeout` by the conductor (the
    /// demand's form; its deadline only keeps the conductor from staying stuck).
    Channel,
    /// B3: a `Mutex<bool>` and a `Condvar`, waited on with no deadline.
    Condvar,
    /// B1F: B1 on a flag (`frame.md` amendment 32 point 3): the waker sets an `AtomicBool`
    /// (`SeqCst`) then calls `Thread::unpark`; the conductor takes the flag just before it parks
    /// and at each return of `park`, and counts a wake only with the flag up — a return without
    /// it counted in `spurious_returns` and followed by a new `park`.
    FlaggedUnpark,
    /// B1F-store: what the write of the flag alone costs the waker, timed as the cost of the
    /// other series; then, out of the timing, an `unpark` when the conductor sleeps, so that the
    /// series ends. Its latency is not read: its wake comes from a call out of the timing.
    FlagStore,
}

fn mechanism(id: &str) -> Result<Mechanism, String> {
    match id {
        fields::B1 => Ok(Mechanism::Unpark),
        fields::B2 => Ok(Mechanism::Channel),
        fields::B3 => Ok(Mechanism::Condvar),
        fields::B1F => Ok(Mechanism::FlaggedUnpark),
        fields::B1F_STORE => Ok(Mechanism::FlagStore),
        _ => Err(bench_runner::unknown(fields::WAKE, id)),
    }
}

struct Shared {
    /// Number of wakes the waker has issued.
    issued: Line,
    /// Number of the wake the conductor is ready for.
    ready: Line,
    /// When the waker issued the last wake, in ns from `base` (conductor asleep only).
    sent_at: Line,
    base: Instant,
}

impl Shared {
    /// The lines of a round: `issued` wakes already issued, the conductor ready for none yet, and
    /// the clock started now.
    fn issued(issued: u64) -> Self {
        Shared {
            issued: Line(AtomicU64::new(issued)),
            ready: Line(AtomicU64::new(u64::MAX)),
            sent_at: Line(AtomicU64::new(0)),
            base: Instant::now(),
        }
    }

    fn now(&self) -> u64 {
        whole_nanos(self.base.elapsed())
    }
}

/// The ways a conductor is woken by, all made for each round whichever is used, in this order:
/// the lock and its condition of B3, the flag of B1F, and the channel of B2, of `capacity`
/// messages.
fn ways(
    capacity: usize,
) -> (
    (Mutex<bool>, Condvar),
    AtomicBool,
    SyncSender<()>,
    Receiver<()>,
) {
    let pair = (Mutex::new(false), Condvar::new());
    let flag = AtomicBool::new(false);
    let (sender, receiver) = sync_channel::<()>(capacity);
    (pair, flag, sender, receiver)
}

fn lock(m: &Mutex<bool>) -> MutexGuard<'_, bool> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The waker's side of a mechanism.
enum Waker<'a> {
    Unpark(Thread),
    Channel(SyncSender<()>),
    Condvar(&'a (Mutex<bool>, Condvar)),
    /// B1F: the flag set, then the unpark.
    Flagged(Thread, &'a AtomicBool),
    /// B1F-store: the flag set; the unpark comes after the timing (`after_timing`).
    FlagStore(Thread, &'a AtomicBool),
}

impl<'a> Waker<'a> {
    /// The waker of `mechanism` for the conductor `thread`.
    fn of(
        mechanism: Mechanism,
        thread: &Thread,
        sender: SyncSender<()>,
        pair: &'a (Mutex<bool>, Condvar),
        flag: &'a AtomicBool,
    ) -> Self {
        match mechanism {
            Mechanism::Unpark => Waker::Unpark(thread.clone()),
            Mechanism::Channel => Waker::Channel(sender),
            Mechanism::Condvar => Waker::Condvar(pair),
            Mechanism::FlaggedUnpark => Waker::Flagged(thread.clone(), flag),
            Mechanism::FlagStore => Waker::FlagStore(thread.clone(), flag),
        }
    }

    /// Wakes the conductor — or, for B1F-store, sets its flag only —; false when the wake could
    /// not be given (a full channel). What the series times.
    fn wake(&self) -> bool {
        match self {
            Waker::Unpark(thread) => {
                thread.unpark();
                true
            }
            Waker::Channel(sender) => sender.try_send(()).is_ok(),
            Waker::Condvar(pair) => {
                *lock(&pair.0) = true;
                pair.1.notify_one();
                true
            }
            Waker::Flagged(thread, flag) => {
                flag.store(true, Ordering::SeqCst);
                thread.unpark();
                true
            }
            Waker::FlagStore(_, flag) => {
                flag.store(true, Ordering::SeqCst);
                true
            }
        }
    }

    /// Out of the timing, the conductor asleep: B1F-store unparks it, so that its series ends;
    /// nothing for the others.
    fn after_timing(&self) {
        if let Waker::FlagStore(thread, _) = self {
            thread.unpark();
        }
    }
}

/// What the conductor of one round saw.
#[derive(Default)]
struct Seen {
    latencies: Vec<u64>,
    /// Returns from the wait with no wake issued.
    spurious: u64,
    /// Wakes found issued before the conductor began to wait (asleep only, past the warm-up):
    /// not a wake of a sleeping thread, left out of the latencies.
    issued_before_waiting: u64,
}

/// The conductor's side: `count` wakes, the first `warmup` left out of the latencies, added to
/// what the series has seen.
fn conduct(
    mechanism: Mechanism,
    awake: bool,
    (count, warmup): (u64, u64),
    shared: &Shared,
    (pair, receiver, flag): (&(Mutex<bool>, Condvar), &Receiver<()>, &AtomicBool),
    timeout: Duration,
    seen: &mut Seen,
) -> Result<(), String> {
    // Takes what a wake left: the token, the message, the flag. `given`: the wake was given
    // before it was announced (conductor awake), so it is there, and its absence is an error.
    // Otherwise (conductor asleep) the waker announces the wake before it calls, and a conductor
    // that sees the announcement may run ahead of the call: it waits for it for good.
    let take = |given: bool| -> Result<(), String> {
        match mechanism {
            Mechanism::Unpark => thread::park(),
            Mechanism::Channel if given => receiver
                .try_recv()
                .map_err(|e| format!("B2: no message after a wake ({e})"))?,
            Mechanism::Channel => receiver
                .recv()
                .map_err(|_| "B2: the waker went away".to_owned())?,
            Mechanism::Condvar => {
                let mut flag = lock(&pair.0);
                while !given && !*flag {
                    flag = pair.1.wait(flag).unwrap_or_else(PoisonError::into_inner);
                }
                if !*flag {
                    return Err("B3: no flag after a wake".into());
                }
                *flag = false;
            }
            // The flag taken; a token the unpark left stays, as in the engine's wait.
            Mechanism::FlaggedUnpark | Mechanism::FlagStore if given => {
                if !flag.swap(false, Ordering::SeqCst) {
                    return Err("B1F: no flag after a wake".into());
                }
            }
            Mechanism::FlaggedUnpark | Mechanism::FlagStore => {
                while !flag.swap(false, Ordering::SeqCst) {
                    thread::park();
                }
            }
        }
        Ok(())
    };
    for i in 0..count {
        shared.ready.0.store(i, Ordering::Release);
        if awake {
            while shared.issued.0.load(Ordering::Acquire) <= i {
                std::hint::spin_loop();
            }
            take(true)?;
            continue;
        }
        if shared.issued.0.load(Ordering::Acquire) > i {
            // Counted as the latencies are: the warm-up left out.
            seen.issued_before_waiting += u64::from(i >= warmup);
            take(false)?;
            continue;
        }
        loop {
            match mechanism {
                Mechanism::Unpark => thread::park(),
                Mechanism::Channel => match receiver.recv_timeout(timeout) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err("B2: the waker went away".into());
                    }
                },
                // With no deadline, as B1 in `park`: the waker always wakes it. A return with
                // the flag still down is a return with no wake.
                Mechanism::Condvar => {
                    let mut flag = lock(&pair.0);
                    while !*flag {
                        flag = pair.1.wait(flag).unwrap_or_else(PoisonError::into_inner);
                        seen.spurious += u64::from(!*flag);
                    }
                    *flag = false;
                }
                // The flag taken just before the park, and at each return: a return without it
                // is not a wake, and parks again.
                Mechanism::FlaggedUnpark | Mechanism::FlagStore => {
                    if !flag.swap(false, Ordering::SeqCst) {
                        loop {
                            thread::park();
                            if flag.swap(false, Ordering::SeqCst) {
                                break;
                            }
                            seen.spurious += 1;
                        }
                    }
                }
            }
            if shared.issued.0.load(Ordering::Acquire) > i {
                break;
            }
            seen.spurious += 1;
        }
        let resumed = shared.now();
        // B1F-store is woken by a call out of the timing: its latency is not read.
        if i >= warmup && mechanism != Mechanism::FlagStore {
            let sent = shared.sent_at.0.load(Ordering::Relaxed);
            seen.latencies.push(resumed.saturating_sub(sent));
        }
    }
    shared.ready.0.store(count, Ordering::Release);
    Ok(())
}

/// The settings of part B, as the command gives them.
struct Params {
    mechanisms: Vec<(String, Mechanism)>,
    waker_states: Vec<String>,
    conductor_states: Vec<String>,
    wakes: u64,
    round_wakes: u64,
    warmup_wakes: u64,
    settle: Duration,
    channel_capacity: usize,
    timeout: Duration,
    clock_pairs: u64,
    /// The changes of the clock whose mean step gives the step of the clock.
    tick_changes: u64,
    /// The share of the cheapest calls, in percent, whose mean Q-W3 reads (`lowest_mean`).
    kept_percent: u64,
    seed: u64,
}

fn params(r: &ParamsReader) -> Result<Params, String> {
    let mechanisms = r
        .texts(fields::MECHANISMS)?
        .into_iter()
        .map(|id| mechanism(&id).map(|m| (id, m)))
        .collect::<Result<Vec<_>, _>>()?;
    let states = |key: &str, known: [&str; 2]| -> Result<Vec<String>, String> {
        let list = r.texts(key)?;
        match list.iter().find(|s| !known.contains(&s.as_str())) {
            Some(bad) => Err(format!("{key}: unknown '{bad}'")),
            None => Ok(list),
        }
    };
    let p = Params {
        mechanisms,
        waker_states: states(fields::WAKER_STATES, [fields::IDLE, fields::COMPUTING])?,
        conductor_states: states(fields::CONDUCTOR_STATES, [fields::ASLEEP, fields::AWAKE])?,
        wakes: r.whole(fields::WAKES)?,
        round_wakes: r.whole(fields::ROUND_WAKES)?,
        warmup_wakes: r.whole(fields::WARMUP_WAKES)?,
        settle: r.micros(fields::SETTLE_US)?,
        channel_capacity: r.count(fields::CHANNEL_CAPACITY)?,
        timeout: r.millis(fields::TIMEOUT_MS)?,
        clock_pairs: r.whole(fields::CLOCK_PAIRS)?,
        tick_changes: r.whole(fields::TICK_CHANGES)?,
        kept_percent: r.whole(fields::KEPT_PERCENT)?,
        seed: r.whole(fields::SEED)?,
    };
    if p.mechanisms.is_empty() || p.wakes == 0 || p.round_wakes == 0 || p.channel_capacity == 0 {
        return Err(
            "part B needs mechanisms, wakes, round wakes and a channel of one at least".into(),
        );
    }
    if !(1..=bench_runner::WHOLE_PERCENT).contains(&p.kept_percent) {
        return Err(format!(
            "part B: kept_percent is {}, not a share of 1 to {} %",
            p.kept_percent,
            bench_runner::WHOLE_PERCENT
        ));
    }
    Ok(p)
}

/// What a series gathers over its rounds.
#[derive(Default)]
struct Series {
    seen: Seen,
    costs: Vec<u64>,
    clock_pairs_ns: Vec<u64>,
    refused: u64,
    rounds: u64,
    /// The number of latencies kept at the end of each round: where each round's begin.
    round_ends: Vec<usize>,
}

impl Series {
    /// A series whose lists hold all its rounds: none grows between two wakes. Latencies are
    /// kept with the conductor asleep only, and never for B1F-store, woken out of the timing.
    fn new(p: &Params, mechanism: Mechanism, awake: bool) -> Result<Self, String> {
        let rounds = p.wakes.div_ceil(p.round_wakes);
        let size = |n: u64| usize::try_from(n).map_err(|e| e.to_string());
        let wakes = size(p.wakes)?;
        Ok(Series {
            seen: Seen {
                latencies: Vec::with_capacity(if latencies_read(mechanism, awake) {
                    wakes
                } else {
                    0
                }),
                ..Seen::default()
            },
            costs: Vec::with_capacity(wakes),
            clock_pairs_ns: Vec::with_capacity(size(p.clock_pairs.saturating_mul(rounds))?),
            round_ends: Vec::with_capacity(size(rounds)?),
            ..Series::default()
        })
    }
}

/// One round: a fresh conductor, `count` wakes of which the first `warmup` are not kept.
fn round(
    mechanism: Mechanism,
    computing: bool,
    awake: bool,
    count: u64,
    p: &Params,
    series: &mut Series,
) -> Result<(), String> {
    let shared = Shared::issued(0);
    let (pair, flag, sender, receiver) = ways(p.channel_capacity);
    let total = count + p.warmup_wakes;
    for _ in 0..p.clock_pairs {
        let a = shared.now();
        let b = shared.now();
        series.clock_pairs_ns.push(b - a);
    }
    let (shared, pair, flag, timeout) = (&shared, &pair, &flag, p.timeout);
    // The conductor writes into the series' own lists, reserved for every round.
    let seen = &mut series.seen;
    thread::scope(|scope| {
        let conductor = scope.spawn(move || {
            conduct(
                mechanism,
                awake,
                (total, p.warmup_wakes),
                shared,
                (pair, &receiver, flag),
                timeout,
                seen,
            )
        });
        let waker = Waker::of(mechanism, conductor.thread(), sender, pair, flag);
        for i in 0..total {
            while shared.ready.0.load(Ordering::Acquire) != i {
                if conductor.is_finished() {
                    break;
                }
                std::hint::spin_loop();
            }
            if computing {
                load::during(p.settle, i);
            } else {
                thread::sleep(p.settle);
            }
            let (given, cost) = if awake {
                let a = shared.now();
                let given = waker.wake();
                let b = shared.now();
                shared.issued.0.store(i + 1, Ordering::Release);
                (given, b - a)
            } else {
                shared.sent_at.0.store(shared.now(), Ordering::Relaxed);
                shared.issued.0.store(i + 1, Ordering::Release);
                let a = shared.now();
                let given = waker.wake();
                let cost = shared.now() - a;
                waker.after_timing();
                (given, cost)
            };
            if i >= p.warmup_wakes {
                series.costs.push(cost);
            }
            series.refused += u64::from(!given);
        }
        // The sender goes before the join: a conductor still in its wait sees it gone.
        drop(waker);
        conductor
            .join()
            .map_err(|_| "the conductor thread panicked".to_owned())?
    })?;
    series.rounds += 1;
    series.round_ends.push(series.seen.latencies.len());
    Ok(())
}

/// Whether a series reads latencies: a conductor asleep only, and never B1F-store, woken by a
/// call out of the timing.
fn latencies_read(mechanism: Mechanism, awake: bool) -> bool {
    !awake && mechanism != Mechanism::FlagStore
}

/// The quantile read of each round's latencies: its p99.
const ROUND_QUANTILE: f64 = bench_runner::P99;

/// The p99 of the latencies of each round (`frame.md` amendment 32 point 3, the entry of the
/// rule of the latency of B1F against B1): each round's latencies sorted apart, its p99 decided by
/// the hundred or so highest of its 10^4 at the default; published in the order of the rounds, so
/// that a drift from one to the next shows; then their median and interquartile range, the two
/// numbers the noise rule reads. `null` when no latency is read.
fn latency_p99_per_round(latencies: &[u64], round_ends: &[usize]) -> Value {
    let mut p99s = Vec::with_capacity(round_ends.len());
    // One list for every round, sorted apart.
    let mut round = Vec::new();
    let mut begin = 0;
    for &end in round_ends {
        round.clear();
        round.extend(
            latencies
                .get(begin..end)
                .unwrap_or_default()
                .iter()
                .map(|&x| x as f64),
        );
        begin = end;
        if round.is_empty() {
            continue;
        }
        round.sort_unstable_by(f64::total_cmp);
        p99s.push(bench_runner::quantile(&round, ROUND_QUANTILE));
    }
    if p99s.is_empty() {
        return Value::Null;
    }
    let mut sorted = p99s.clone();
    sorted.sort_unstable_by(f64::total_cmp);
    let (median, iqr) = bench_runner::median_iqr(&sorted);
    json!({ "rounds": p99s.len(), "median": median, fields::IQR: iqr, "p99s": p99s })
}

pub fn run(r: &ParamsReader) -> Result<(Value, Value), String> {
    let p = params(r)?;
    let mut rng = SplitMix64::new(p.seed);
    let (mut out, mut raw) = (Vec::new(), Vec::new());
    // The step of the clock, measured as every bench measures it (bench/shared).
    let tick = bench_runner::clock_step_ns(p.tick_changes);
    for waker_state in &p.waker_states {
        for conductor_state in &p.conductor_states {
            let (computing, awake) = (
                waker_state == fields::COMPUTING,
                conductor_state == fields::AWAKE,
            );
            eprintln!("B: waker {waker_state}, conductor {conductor_state}");
            let mut all: Vec<Series> = p
                .mechanisms
                .iter()
                .map(|(_, mechanism)| Series::new(&p, *mechanism, awake))
                .collect::<Result<_, _>>()?;
            let done = |s: &Series| s.costs.len() as u64;
            while all.iter().any(|s| done(s) < p.wakes) {
                for k in rng.order(p.mechanisms.len()) {
                    let count = p.round_wakes.min(p.wakes - done(&all[k]));
                    if count > 0 {
                        round(p.mechanisms[k].1, computing, awake, count, &p, &mut all[k])?;
                    }
                }
            }
            for ((id, mechanism), mut s) in p.mechanisms.iter().zip(all) {
                let latencies_read = latencies_read(*mechanism, awake);
                let per_round = if latencies_read {
                    latency_p99_per_round(&s.seen.latencies, &s.round_ends)
                } else {
                    Value::Null
                };
                raw.push(json!({
                    fields::WAKE: id, fields::WAKER: waker_state, fields::CONDUCTOR: conductor_state,
                    fields::LATENCY_NS: s.seen.latencies, "cost_ns": s.costs,
                }));
                let cost = stats::durations(&mut s.costs);
                let clock_pairs_ns = stats::durations(&mut s.clock_pairs_ns);
                // A mean not measured (`null`) gives none (`null`), never a figure of 0.
                let corrected = cost["mean"].as_f64().unwrap_or(f64::NAN)
                    - clock_pairs_ns["mean"].as_f64().unwrap_or(f64::NAN);
                // The same, on the lowest share of each (both lists sorted by `durations`): what
                // a few preempted calls add to the mean is left out on both sides. The cut is not
                // free of bias: with no call preempted, it lowers each mean by at most the share
                // left out of the spread of its values (`stats::lowest_mean`). Read by Q-W3 and
                // Q-W4.
                let lowest_corrected = stats::lowest_mean(&s.costs, p.kept_percent)
                    - stats::lowest_mean(&s.clock_pairs_ns, p.kept_percent);
                out.push(json!({
                    fields::WAKE: id,
                    fields::WAKER: waker_state,
                    fields::CONDUCTOR: conductor_state,
                    fields::WAKES: s.costs.len(),
                    "rounds": s.rounds,
                    fields::LATENCY_NS: if latencies_read { stats::durations(&mut s.seen.latencies) } else { Value::Null },
                    fields::LATENCY_P99_PER_ROUND: per_round,
                    fields::WAKER_COST_NS: cost,
                    "clock_pair_ns": clock_pairs_ns,
                    fields::WAKER_COST_MEAN: corrected,
                    fields::WAKER_COST_LOWEST_MEAN: lowest_corrected,
                    "wakes_refused": s.refused,
                    "spurious_returns": s.seen.spurious,
                    "issued_before_waiting": s.seen.issued_before_waiting,
                }));
            }
        }
    }
    Ok((
        json!({
            fields::SETTLE_US: whole_nanos(p.settle) / NANOS_PER_MICRO,
            fields::CHANNEL_CAPACITY: p.channel_capacity,
            fields::CLOCK_TICK_NS: tick,
            fields::KEPT_PERCENT: p.kept_percent,
            "load_rounds_per_look": bench_runner::ROUNDS_PER_LOOK,
            fields::SERIES: out,
        }),
        json!(raw),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params_for_test(mechanisms: &[&str]) -> Params {
        Params {
            mechanisms: mechanisms
                .iter()
                .map(|id| ((*id).to_owned(), mechanism(id).unwrap_or(Mechanism::Unpark)))
                .collect(),
            waker_states: vec!["idle".into()],
            conductor_states: vec!["asleep".into()],
            wakes: 20,
            round_wakes: 10,
            warmup_wakes: 2,
            settle: Duration::from_micros(50),
            channel_capacity: 1,
            timeout: Duration::from_millis(100),
            clock_pairs: 4,
            tick_changes: 4,
            kept_percent: 99,
            seed: 1,
        }
    }

    #[test]
    fn every_wake_reaches_the_conductor_asleep_or_awake() {
        let p = params_for_test(&["B1", "B2", "B3", "B1F", "B1F-store"]);
        for (_, m) in &p.mechanisms {
            for awake in [false, true] {
                for computing in [false, true] {
                    let mut s = Series::default();
                    let done = round(*m, computing, awake, 10, &p, &mut s);
                    assert!(done.is_ok(), "{m:?} awake {awake}: {done:?}");
                    assert_eq!(s.costs.len(), 10, "{m:?}");
                    assert_eq!(s.refused, 0, "{m:?}");
                    if awake || *m == Mechanism::FlagStore {
                        // Awake, or woken out of the timing: no latency read.
                        assert!(s.seen.latencies.is_empty());
                    } else {
                        assert_eq!(
                            s.seen.latencies.len() as u64 + s.seen.issued_before_waiting,
                            10,
                            "{m:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_wake_announced_before_it_is_given_is_waited_for() {
        for m in [
            Mechanism::Unpark,
            Mechanism::Channel,
            Mechanism::Condvar,
            Mechanism::FlaggedUnpark,
        ] {
            // The waker has announced wake 0 (as it does, asleep, before it calls), not given it.
            let shared = Shared::issued(1);
            let (pair, flag, sender, receiver) = ways(1);
            let (shared, pair, flag) = (&shared, &pair, &flag);
            let mut seen = Seen::default();
            let written = &mut seen;
            let done = thread::scope(|scope| {
                let conductor = scope.spawn(move || {
                    conduct(
                        m,
                        false,
                        (1, 0),
                        shared,
                        (pair, &receiver, flag),
                        Duration::from_millis(100),
                        written,
                    )
                });
                while shared.ready.0.load(Ordering::Acquire) != 0 {
                    std::hint::spin_loop();
                }
                // The conductor has seen the announcement; the call comes after it.
                thread::sleep(Duration::from_millis(20));
                let waker = Waker::of(m, conductor.thread(), sender, pair, flag);
                assert!(waker.wake(), "{m:?}");
                conductor.join()
            });
            assert!(
                matches!(&done, Ok(Ok(()))) && seen.issued_before_waiting == 1,
                "{m:?}: {done:?}, {} issued before waiting",
                seen.issued_before_waiting
            );
        }
    }

    #[test]
    fn a_wake_found_issued_in_the_warm_up_is_not_counted() {
        // Two wakes issued and given before the conductor starts, the first in the warm-up.
        let shared = Shared::issued(2);
        let (pair, flag, sender, receiver) = ways(2);
        for _ in 0..2 {
            assert!(sender.try_send(()).is_ok());
        }
        let mut seen = Seen::default();
        let done = conduct(
            Mechanism::Channel,
            false,
            (2, 1),
            &shared,
            (&pair, &receiver, &flag),
            Duration::from_millis(100),
            &mut seen,
        );
        assert!(done.is_ok(), "{done:?}");
        assert_eq!(seen.issued_before_waiting, 1);
        assert!(seen.latencies.is_empty());
    }

    #[test]
    fn a_kept_share_outside_1_to_100_percent_is_refused() {
        let with = |kept: u64| {
            json!({ "mechanisms": ["B1"], "waker_states": ["idle"], "conductor_states": ["asleep"],
                    "wakes": 10, "round_wakes": 10, "warmup_wakes": 0, "settle_us": 1,
                    "channel_capacity": 1, "timeout_ms": 1, "clock_pairs": 1, "tick_changes": 1,
                    "kept_percent": kept, "seed": 0 })
        };
        assert!(params(&ParamsReader::new(&with(99))).is_ok());
        assert!(params(&ParamsReader::new(&with(100))).is_ok());
        assert!(params(&ParamsReader::new(&with(0))).is_err());
        assert!(params(&ParamsReader::new(&with(101))).is_err());
    }

    /// B1F-store keeps no latency: its series reserves none, as a conductor awake.
    #[test]
    fn a_series_that_reads_no_latency_reserves_none() {
        let p = params_for_test(&["B1", "B1F-store"]);
        let reserved = |m, awake| Series::new(&p, m, awake).map(|s| s.seen.latencies.capacity());
        assert_eq!(reserved(Mechanism::FlagStore, false), Ok(0));
        assert_eq!(reserved(Mechanism::Unpark, true), Ok(0));
        assert!(reserved(Mechanism::Unpark, false).is_ok_and(|n| n >= 20));
    }

    /// The p99 of each round is published in the order of the rounds, a drift from one to the
    /// next kept; the median and the interquartile range are read on them sorted.
    #[test]
    fn the_p99_of_each_round_keeps_the_order_of_the_rounds() {
        // Three rounds of one latency each, the slowest first.
        let read = latency_p99_per_round(&[300, 100, 200], &[1, 2, 3]);
        assert_eq!(read["p99s"], json!([300.0, 100.0, 200.0]));
        assert_eq!(read["median"], json!(200.0));
        assert_eq!(read["rounds"], json!(3));
        assert_eq!(latency_p99_per_round(&[], &[0]), Value::Null);
    }

    #[test]
    fn unknown_names_are_refused() {
        assert!(mechanism("B4").is_err());
        let v = json!({ "mechanisms": ["B1"], "waker_states": ["busy"], "conductor_states": ["asleep"] });
        assert!(params(&ParamsReader::new(&v)).is_err());
    }
}
