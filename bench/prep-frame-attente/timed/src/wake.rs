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

use crate::params::Reader;
use crate::stats::{self, Rng};
use crate::{load, nanos};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mechanism {
    /// B1: `Thread::unpark`, the conductor in `park`.
    Unpark,
    /// B2: `sync_channel(n)`, `try_send` by the waker, `recv_timeout` by the conductor.
    Channel,
    /// B3: a `Mutex<bool>` and a `Condvar`.
    Condvar,
}

fn mechanism(id: &str) -> Result<Mechanism, String> {
    match id {
        "B1" => Ok(Mechanism::Unpark),
        "B2" => Ok(Mechanism::Channel),
        "B3" => Ok(Mechanism::Condvar),
        _ => Err(format!("unknown wake '{id}'")),
    }
}

/// A value alone on its cache line, so that the conductor spinning on one does not slow the
/// writes to another. 128 bytes: the line of the reference machine's cores, and twice that of
/// most others, so never too small.
#[repr(align(128))]
struct Line(AtomicU64);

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
    fn now(&self) -> u64 {
        nanos(self.base.elapsed())
    }
}

fn lock(m: &Mutex<bool>) -> MutexGuard<'_, bool> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The waker's side of a mechanism.
enum Waker<'a> {
    Unpark(Thread),
    Channel(SyncSender<()>),
    Condvar(&'a (Mutex<bool>, Condvar)),
}

impl Waker<'_> {
    /// Wakes the conductor; false when the wake could not be given (a full channel).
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
        }
    }
}

/// What the conductor of one round saw.
#[derive(Default)]
struct Seen {
    latencies: Vec<u64>,
    /// Returns from the wait with no wake issued.
    spurious: u64,
    /// Wakes found issued before the conductor began to wait (asleep only): not a wake of a
    /// sleeping thread, left out of the latencies.
    issued_before_waiting: u64,
}

/// The conductor's side: `count` wakes, the first `warmup` left out of the latencies.
fn conduct(
    mechanism: Mechanism,
    awake: bool,
    (count, warmup): (u64, u64),
    shared: &Shared,
    pair: &(Mutex<bool>, Condvar),
    receiver: &Receiver<()>,
    timeout: Duration,
) -> Result<Seen, String> {
    let mut seen = Seen {
        latencies: Vec::with_capacity(usize::try_from(count).unwrap_or(0)),
        ..Seen::default()
    };
    // Takes what a wake left without waiting: the token, the message, the flag.
    let take = || -> Result<(), String> {
        match mechanism {
            Mechanism::Unpark => thread::park(),
            Mechanism::Channel => receiver
                .try_recv()
                .map_err(|e| format!("B2: no message after a wake ({e})"))?,
            Mechanism::Condvar => {
                let mut flag = lock(&pair.0);
                if !*flag {
                    return Err("B3: no flag after a wake".into());
                }
                *flag = false;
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
            take()?;
            continue;
        }
        if shared.issued.0.load(Ordering::Acquire) > i {
            seen.issued_before_waiting += 1;
            take()?;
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
                Mechanism::Condvar => {
                    let mut flag = lock(&pair.0);
                    while !*flag {
                        let (back, result) = pair
                            .1
                            .wait_timeout(flag, timeout)
                            .unwrap_or_else(PoisonError::into_inner);
                        flag = back;
                        if result.timed_out() {
                            break;
                        }
                    }
                    *flag = false;
                }
            }
            if shared.issued.0.load(Ordering::Acquire) > i {
                break;
            }
            seen.spurious += 1;
        }
        let resumed = shared.now();
        if i >= warmup {
            let sent = shared.sent_at.0.load(Ordering::Relaxed);
            seen.latencies.push(resumed.saturating_sub(sent));
        }
    }
    shared.ready.0.store(count, Ordering::Release);
    Ok(seen)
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
    timer_pairs: u64,
    seed: u64,
}

fn params(r: &Reader) -> Result<Params, String> {
    let mechanisms = r
        .texts("mechanisms")?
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
        waker_states: states("waker_states", ["idle", "computing"])?,
        conductor_states: states("conductor_states", ["asleep", "awake"])?,
        wakes: r.whole("wakes")?,
        round_wakes: r.whole("round_wakes")?,
        warmup_wakes: r.whole("warmup_wakes")?,
        settle: Duration::from_micros(r.whole("settle_us")?),
        channel_capacity: usize::try_from(r.whole("channel_capacity")?)
            .map_err(|e| e.to_string())?,
        timeout: Duration::from_millis(r.whole("timeout_ms")?),
        timer_pairs: r.whole("timer_pairs")?,
        seed: r.whole("seed")?,
    };
    if p.mechanisms.is_empty() || p.wakes == 0 || p.round_wakes == 0 || p.channel_capacity == 0 {
        return Err(
            "part B needs mechanisms, wakes, round wakes and a channel of one at least".into(),
        );
    }
    Ok(p)
}

/// What a series gathers over its rounds.
#[derive(Default)]
struct Series {
    seen: Seen,
    costs: Vec<u64>,
    timer: Vec<u64>,
    refused: u64,
    rounds: u64,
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
    let shared = Shared {
        issued: Line(AtomicU64::new(0)),
        ready: Line(AtomicU64::new(u64::MAX)),
        sent_at: Line(AtomicU64::new(0)),
        base: Instant::now(),
    };
    let pair = (Mutex::new(false), Condvar::new());
    let (sender, receiver) = sync_channel::<()>(p.channel_capacity);
    let total = count + p.warmup_wakes;
    for _ in 0..p.timer_pairs {
        let a = shared.now();
        let b = shared.now();
        series.timer.push(b - a);
    }
    let (shared, pair, timeout) = (&shared, &pair, p.timeout);
    let seen = thread::scope(|scope| {
        let conductor = scope.spawn(move || {
            conduct(
                mechanism,
                awake,
                (total, p.warmup_wakes),
                shared,
                pair,
                &receiver,
                timeout,
            )
        });
        let waker = match mechanism {
            Mechanism::Unpark => Waker::Unpark(conductor.thread().clone()),
            Mechanism::Channel => Waker::Channel(sender),
            Mechanism::Condvar => Waker::Condvar(pair),
        };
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
                (given, shared.now() - a)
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
    series.seen.latencies.extend(seen.latencies);
    series.seen.spurious += seen.spurious;
    series.seen.issued_before_waiting += seen.issued_before_waiting;
    series.rounds += 1;
    Ok(())
}

pub fn run(r: &Reader) -> Result<(Value, Value), String> {
    let p = params(r)?;
    let mut rng = Rng::new(p.seed);
    let (mut out, mut raw) = (Vec::new(), Vec::new());
    for waker_state in &p.waker_states {
        for conductor_state in &p.conductor_states {
            let (computing, awake) = (waker_state == "computing", conductor_state == "awake");
            eprintln!("B: waker {waker_state}, conductor {conductor_state}");
            let mut all: Vec<Series> = p.mechanisms.iter().map(|_| Series::default()).collect();
            let done = |s: &Series| s.costs.len() as u64;
            while all.iter().any(|s| done(s) < p.wakes) {
                for k in rng.order(p.mechanisms.len()) {
                    let count = p.round_wakes.min(p.wakes - done(&all[k]));
                    if count > 0 {
                        round(p.mechanisms[k].1, computing, awake, count, &p, &mut all[k])?;
                    }
                }
            }
            for ((id, _), mut s) in p.mechanisms.iter().zip(all) {
                raw.push(json!({
                    "wake": id, "waker": waker_state, "conductor": conductor_state,
                    "latency_ns": s.seen.latencies, "cost_ns": s.costs,
                }));
                let cost = stats::durations(&mut s.costs);
                let timer = stats::durations(&mut s.timer);
                let corrected =
                    cost["mean"].as_f64().unwrap_or(0.0) - timer["mean"].as_f64().unwrap_or(0.0);
                out.push(json!({
                    "wake": id,
                    "waker": waker_state,
                    "conductor": conductor_state,
                    "wakes": s.costs.len(),
                    "rounds": s.rounds,
                    "latency_ns": if awake { Value::Null } else { stats::durations(&mut s.seen.latencies) },
                    "waker_cost_ns": cost,
                    "clock_pair_ns": timer,
                    "waker_cost_mean_less_clock_ns": corrected,
                    "wakes_refused": s.refused,
                    "spurious_returns": s.seen.spurious,
                    "issued_before_waiting": s.seen.issued_before_waiting,
                }));
            }
        }
    }
    Ok((
        json!({
            "settle_us": nanos(p.settle) / 1000,
            "channel_capacity": p.channel_capacity,
            "series": out,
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
            timer_pairs: 4,
            seed: 1,
        }
    }

    #[test]
    fn every_wake_reaches_the_conductor_asleep_or_awake() {
        let p = params_for_test(&["B1", "B2", "B3"]);
        for (_, m) in &p.mechanisms {
            for awake in [false, true] {
                for computing in [false, true] {
                    let mut s = Series::default();
                    let done = round(*m, computing, awake, 10, &p, &mut s);
                    assert!(done.is_ok(), "{m:?} awake {awake}: {done:?}");
                    assert_eq!(s.costs.len(), 10, "{m:?}");
                    assert_eq!(s.refused, 0, "{m:?}");
                    if awake {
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
    fn unknown_names_are_refused() {
        assert!(mechanism("B4").is_err());
        let v = json!({ "mechanisms": ["B1"], "waker_states": ["busy"], "conductor_states": ["asleep"] });
        assert!(params(&Reader(&v)).is_err());
    }
}
