//! Part C: the reference queues.
//!
//! - C1: `crossbeam_deque::Worker` and its `Stealer`s: one owner pushes then pops `n` items
//!   per frame while the stealers steal; allocations per frame, ns per push, per pop, per
//!   successful steal and per empty steal.
//! - C2: `crossbeam_deque::Injector`, producers and consumers.
//! - C3: `crossbeam_queue::ArrayQueue`, bounded, the same loads as C2.
//!
//! Every thread is interactive. Each operation of C2, C3 and each steal of C1 is timed by two
//! reads of the clock around it, kept in a histogram made before the loop (no allocation of
//! the bench's own in a counted window); the cost of the two reads is published beside.

use crate::args::Args;
use crate::platform::{self, Class};
use crate::stats::{Histogram, allocations, summary};
use crossbeam_deque::{Injector, Steal, Worker};
use crossbeam_queue::ArrayQueue;
use serde_json::{Value, json};
use std::hint::{black_box, spin_loop};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub fn run(args: &mut Args) -> Result<Value, String> {
    let sizes: Vec<u64> = args.list("sizes")?;
    let frames: u64 = args.value("frames")?;
    let warmup: u64 = args.value("warmup-frames")?;
    let stealers: usize = args.value("stealers")?;
    let producers: Vec<usize> = args.list("producers")?;
    let consumers: usize = args.value("consumers")?;
    let items: u64 = args.value("items")?;
    let capacity: usize = args.value("capacity")?;
    if producers.contains(&0) || consumers == 0 || capacity == 0 || frames == 0 {
        return Err("producers, consumers, capacity and frames must be positive".into());
    }

    let c1: Vec<Value> = sizes
        .iter()
        .map(|&n| worker_and_stealers(n, frames, warmup, stealers))
        .collect();
    let mut c2 = Vec::new();
    let mut c3 = Vec::new();
    for &p in &producers {
        let injector: Injector<u64> = Injector::new();
        c2.push(shared_queue(
            p,
            consumers,
            items,
            &|v| {
                injector.push(v);
                true
            },
            &|| match injector.steal() {
                Steal::Success(v) => Got::Item(v),
                Steal::Empty => Got::Empty,
                Steal::Retry => Got::Retry,
            },
        ));
        let bounded: ArrayQueue<u64> = ArrayQueue::new(capacity);
        c3.push(shared_queue(
            p,
            consumers,
            items,
            &|v| bounded.push(v).is_ok(),
            &|| bounded.pop().map_or(Got::Empty, Got::Item),
        ));
    }
    Ok(json!({
        "clock_overhead_ns": crate::stats::clock_overhead(10_000),
        "c1_worker_and_stealers": c1,
        "c2_injector": c2,
        "c3_array_queue": { "capacity": capacity, "runs": c3 },
    }))
}

/// C1 at `n` items per frame.
fn worker_and_stealers(n: u64, frames: u64, warmup: u64, stealers: usize) -> Value {
    let worker: Worker<u64> = Worker::new_lifo();
    let in_frame = AtomicBool::new(false);
    let measuring = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let barrier = Barrier::new(stealers + 1);
    let handles_of_stealers: Vec<_> = (0..stealers).map(|_| worker.stealer()).collect();
    std::thread::scope(|scope| {
        let (in_frame, measuring, stop, barrier) = (&in_frame, &measuring, &stop, &barrier);
        let thieves: Vec<_> = handles_of_stealers
            .into_iter()
            .map(|stealer| {
                scope.spawn(move || {
                    let _posed = platform::pose(Class::Interactive);
                    let (mut success, mut empty, mut retry) =
                        (Histogram::new(), Histogram::new(), Histogram::new());
                    let mut stolen = 0_u64;
                    barrier.wait();
                    while !stop.load(Ordering::Acquire) {
                        if !in_frame.load(Ordering::Acquire) {
                            spin_loop();
                            continue;
                        }
                        let kept = measuring.load(Ordering::Relaxed);
                        let start = Instant::now();
                        let outcome = stealer.steal();
                        let took = start.elapsed().as_nanos() as u64;
                        match outcome {
                            Steal::Success(v) => {
                                black_box(v);
                                stolen += 1;
                                if kept {
                                    success.record(took);
                                }
                            }
                            Steal::Empty if kept => empty.record(took),
                            Steal::Retry if kept => retry.record(took),
                            _ => {}
                        }
                    }
                    (success, empty, retry, stolen, platform::read_class())
                })
            })
            .collect();
        let owner = scope.spawn(move || {
            let _posed = platform::pose(Class::Interactive);
            let class = platform::read_class();
            let kept = usize::try_from(frames).unwrap_or(0);
            let (mut pushes, mut pops, mut allocated) = (
                Vec::with_capacity(kept),
                Vec::with_capacity(kept),
                Vec::with_capacity(kept),
            );
            let mut popped_total = 0_u64;
            barrier.wait();
            for frame in 0..warmup + frames {
                let keep = frame >= warmup;
                measuring.store(keep, Ordering::Relaxed);
                let before = allocations();
                in_frame.store(true, Ordering::Release);
                let start = Instant::now();
                for item in 0..n {
                    worker.push(item);
                }
                let pushed = Instant::now();
                let mut popped = 0_u64;
                while let Some(item) = worker.pop() {
                    black_box(item);
                    popped += 1;
                }
                let done = Instant::now();
                in_frame.store(false, Ordering::Release);
                let after = allocations();
                popped_total += popped;
                if keep {
                    pushes.push(pushed.duration_since(start).as_nanos() as f64 / n as f64);
                    if popped > 0 {
                        pops.push(done.duration_since(pushed).as_nanos() as f64 / popped as f64);
                    }
                    allocated.push((after - before) as f64);
                }
            }
            stop.store(true, Ordering::Release);
            let frames_allocating = allocated.iter().filter(|a| **a > 0.0).count();
            let total_allocated: f64 = allocated.iter().sum();
            json!({
                "owner_class_read": class,
                "push_ns_per_item": summary(&mut pushes),
                "pop_ns_per_item": summary(&mut pops),
                "allocations_steady": {
                    "total": total_allocated,
                    "frames_with_allocations": frames_allocating,
                    "per_frame": summary(&mut allocated),
                },
                "popped_by_owner": popped_total,
            })
        });
        let mut result = owner.join().unwrap_or(Value::Null);
        let (mut success, mut empty, mut retry) =
            (Histogram::new(), Histogram::new(), Histogram::new());
        let mut stolen = 0;
        let mut classes = Vec::new();
        for thief in thieves {
            if let Ok((s, e, r, count, class)) = thief.join() {
                success.merge(&s);
                empty.merge(&e);
                retry.merge(&r);
                stolen += count;
                classes.push(class);
            }
        }
        let popped = result["popped_by_owner"].as_u64().unwrap_or(0);
        result["items_per_frame"] = json!(n);
        result["frames"] = json!(frames);
        result["warmup_frames"] = json!(warmup);
        result["stealers"] = json!(stealers);
        result["stealer_classes_read"] = json!(classes);
        result["steal_success_ns"] = success.summary();
        result["steal_empty_ns"] = empty.summary();
        result["steal_retry_ns"] = retry.summary();
        result["stolen"] = json!(stolen);
        result["every_item_taken_once"] = json!(popped + stolen == n * (warmup + frames));
        result
    })
}

fn wait_for(gate: &AtomicBool) {
    while !gate.load(Ordering::Acquire) {
        spin_loop();
    }
}

/// What a consumer got from a shared queue.
enum Got {
    Item(u64),
    Empty,
    Retry,
}

/// C2 or C3: `producers` push `items` in all, `consumers` take them all.
fn shared_queue(
    producers: usize,
    consumers: usize,
    items: u64,
    push: &(dyn Fn(u64) -> bool + Sync),
    pop: &(dyn Fn() -> Got + Sync),
) -> Value {
    let consumed = AtomicU64::new(0);
    // Every thread makes its histograms and poses its class, then meets the others at
    // `ready`; the allocations are read after `ready` and before `go`, a gate of one atomic
    // value (a lock met for the first time there could allocate in the counted window).
    let ready = Barrier::new(producers + consumers + 1);
    let go = AtomicBool::new(false);
    let share = items / producers as u64;
    let before = AtomicU64::new(0);
    std::thread::scope(|scope| {
        let (consumed, ready, go, before) = (&consumed, &ready, &go, &before);
        let makers: Vec<_> = (0..producers)
            .map(|k| {
                let count = share + u64::from(k == 0) * (items % producers as u64);
                scope.spawn(move || {
                    let _posed = platform::pose(Class::Interactive);
                    let mut pushes = Histogram::new();
                    let mut refused = 0_u64;
                    ready.wait();
                    wait_for(go);
                    for item in 0..count {
                        let start = Instant::now();
                        while !push(item) {
                            refused += 1;
                            spin_loop();
                        }
                        pushes.record(start.elapsed().as_nanos() as u64);
                    }
                    (pushes, refused)
                })
            })
            .collect();
        let takers: Vec<_> = (0..consumers)
            .map(|_| {
                scope.spawn(move || {
                    let _posed = platform::pose(Class::Interactive);
                    let (mut got, mut empty, mut retry) =
                        (Histogram::new(), Histogram::new(), Histogram::new());
                    ready.wait();
                    wait_for(go);
                    while consumed.load(Ordering::Relaxed) < items {
                        let start = Instant::now();
                        let outcome = pop();
                        let took = start.elapsed().as_nanos() as u64;
                        match outcome {
                            Got::Item(v) => {
                                black_box(v);
                                got.record(took);
                                consumed.fetch_add(1, Ordering::Relaxed);
                            }
                            Got::Empty => empty.record(took),
                            Got::Retry => retry.record(took),
                        }
                    }
                    (got, empty, retry)
                })
            })
            .collect();
        // The histograms the results are merged into, made before the count starts.
        let mut pushes = Histogram::new();
        let (mut got, mut empty, mut retry) =
            (Histogram::new(), Histogram::new(), Histogram::new());
        ready.wait();
        before.store(allocations(), Ordering::Relaxed);
        let started = Instant::now();
        go.store(true, Ordering::Release);
        let mut refused = 0;
        for maker in makers {
            if let Ok((h, r)) = maker.join() {
                pushes.merge(&h);
                refused += r;
            }
        }
        for taker in takers {
            if let Ok((g, e, r)) = taker.join() {
                got.merge(&g);
                empty.merge(&e);
                retry.merge(&r);
            }
        }
        let seconds = started.elapsed().as_secs_f64();
        // Every histogram was made before `ready`: none is counted. The joins and merges
        // after allocate nothing.
        let allocated = allocations() - before.load(Ordering::Relaxed);
        json!({
            "producers": producers,
            "consumers": consumers,
            "items": items,
            "seconds": seconds,
            "push_ns": pushes.summary(),
            "push_refused_full": refused,
            "pop_item_ns": got.summary(),
            "pop_empty_ns": empty.summary(),
            "pop_retry_ns": retry.summary(),
            "allocations_per_1000_items": allocated as f64 * 1000.0 / items as f64,
            "every_item_taken": got.count() == items,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c1_takes_every_item_once() {
        let result = worker_and_stealers(64, 20, 2, 2);
        assert_eq!(result["every_item_taken_once"], true);
        assert_eq!(result["push_ns_per_item"]["count"], 20);
    }

    #[test]
    fn c2_and_c3_take_every_item() {
        let injector: Injector<u64> = Injector::new();
        let r = shared_queue(
            2,
            2,
            1000,
            &|v| {
                injector.push(v);
                true
            },
            &|| match injector.steal() {
                Steal::Success(v) => Got::Item(v),
                Steal::Empty => Got::Empty,
                Steal::Retry => Got::Retry,
            },
        );
        assert_eq!(r["every_item_taken"], true);
        let bounded: ArrayQueue<u64> = ArrayQueue::new(8);
        let r = shared_queue(3, 2, 1000, &|v| bounded.push(v).is_ok(), &|| {
            bounded.pop().map_or(Got::Empty, Got::Item)
        });
        assert_eq!(r["every_item_taken"], true);
    }
}
