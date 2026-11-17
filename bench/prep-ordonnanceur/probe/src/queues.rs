//! Part C: the reference queues.
//!
//! - C1: `crossbeam_deque::Worker` and its `Stealer`s: one owner pushes then pops `n` items
//!   per frame while the stealers steal; allocations per frame, ns per push, per pop, per
//!   successful steal and per empty steal.
//! - C2: `crossbeam_deque::Injector`, producers and consumers.
//! - C3: `crossbeam_queue::ArrayQueue`, bounded, the same loads as C2.
//!
//! Every thread is interactive. Each operation of C2 and C3 is timed alone by two reads of the
//! clock around it, kept in a histogram made before the loop (no allocation of the bench's own
//! in a counted window): a push refused by a full queue is counted apart, and so is the wait
//! for room of an item that met a full queue. C1 takes its frames in full packets: its times
//! per push, per pop and per steal are sums over a packet, divided by their count; the frames
//! after the last full packet run and are not kept. Each steal is timed alone, by its own pair
//! of reads of the clock; a frame's pushes share one pair, and its pops another. The cost of a
//! pair is measured in each thread that times, at its class, in the form it times with, before
//! the start, and published beside: the bench's command subtracts it before it draws the
//! thresholds.
//!
//! The series (C1 at each size, C2 and C3 at each count of producers) run in an order drawn from
//! the seed the bench's command gives.

use crate::args::Args;
use crate::order;
use crate::platform::{self, Class};
use crate::stats::{CLOCK_OVERHEAD_READS, Histogram, allocations, clock_overhead, summary, to_u64};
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
    let packet_items: u64 = args.value("packet-items")?;
    let seed: u64 = args.value("seed")?;
    if producers.contains(&0) || consumers == 0 || capacity == 0 || frames == 0 {
        return Err("producers, consumers, capacity and frames must be positive".into());
    }
    if sizes.contains(&0) || packet_items == 0 {
        return Err("sizes and packet-items must be positive".into());
    }

    // Every series, in the order drawn from the seed.
    let mut series: Vec<Series> = sizes.iter().map(|&n| Series::C1(n)).collect();
    series.extend(producers.iter().map(|&p| Series::C2(p)));
    series.extend(producers.iter().map(|&p| Series::C3(p)));
    order::shuffle(&mut series, seed);
    let (mut c1, mut c2, mut c3) = (Vec::new(), Vec::new(), Vec::new());
    let mut ran = Vec::with_capacity(series.len());
    for one in series {
        ran.push(one.name());
        match one {
            Series::C1(n) => c1.push(worker_and_stealers(
                n,
                frames,
                warmup,
                stealers,
                packet_items,
            )),
            Series::C2(p) => {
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
            }
            Series::C3(p) => {
                let bounded: ArrayQueue<u64> = ArrayQueue::new(capacity);
                c3.push(shared_queue(
                    p,
                    consumers,
                    items,
                    &|v| bounded.push(v).is_ok(),
                    &|| bounded.pop().map_or(Got::Empty, Got::Item),
                ));
            }
        }
    }
    Ok(json!({
        "order_seed": seed,
        "order": ran,
        "c1_packet_items": packet_items,
        "c1_worker_and_stealers": c1,
        "c2_injector": c2,
        "c3_array_queue": { "capacity": capacity, "runs": c3 },
    }))
}

/// One series of part C: C1 at a number of items per frame, C2 or C3 at a number of producers.
#[derive(Clone, Copy)]
enum Series {
    C1(u64),
    C2(usize),
    C3(usize),
}

impl Series {
    /// The series as the result lists the order: `C1 n=<items>`, `C2 p=<producers>`…
    fn name(self) -> String {
        match self {
            Series::C1(n) => format!("C1 n={n}"),
            Series::C2(p) => format!("C2 p={p}"),
            Series::C3(p) => format!("C3 p={p}"),
        }
    }
}

/// The packet of a frame not kept (warm-up, or after the last full packet): nothing it times is
/// kept.
const NOT_KEPT: u64 = u64::MAX;

/// The outcomes of a steal, as C1 counts them: success, empty, retry.
const OUTCOMES: usize = 3;

/// The gaps (ns) of [`CLOCK_OVERHEAD_READS`] pairs of reads of the clock in the form that times
/// each steal of C1 (`start.elapsed()`), on the calling thread.
fn steal_clock_gaps() -> Vec<f64> {
    let mut gaps = Vec::with_capacity(CLOCK_OVERHEAD_READS);
    for _ in 0..CLOCK_OVERHEAD_READS {
        let start = Instant::now();
        gaps.push(start.elapsed().as_nanos() as f64);
    }
    gaps
}

/// Nanoseconds and count of the timings of one packet.
#[derive(Clone, Copy, Default)]
struct Sum {
    nanoseconds: u64,
    count: u64,
}

impl Sum {
    fn add(&mut self, nanoseconds: u64, count: u64) {
        self.nanoseconds += nanoseconds;
        self.count += count;
    }

    /// The time per item of the packet into `into` when it has any, then a new packet.
    fn flush(&mut self, into: &mut Vec<f64>) {
        if self.count > 0 {
            into.push(self.nanoseconds as f64 / self.count as f64);
        }
        *self = Sum::default();
    }
}

/// C1 at `n` items per frame. The frames kept are taken in full packets of at least
/// `packet_items` items: the time per push, per pop and per steal is the sum of a packet's
/// timings divided by their count, so that no figure rests on one operation shorter than a step
/// of the clock. The frames after the last full packet run, and nothing of theirs is kept (their
/// allocations neither).
fn worker_and_stealers(
    n: u64,
    frames: u64,
    warmup: u64,
    stealers: usize,
    packet_items: u64,
) -> Value {
    // `n` and `packet_items` are positive (checked by `run`).
    let frames_per_packet = packet_items.div_ceil(n);
    let full_packets = frames / frames_per_packet;
    let frames_kept = full_packets * frames_per_packet;
    let packets = usize::try_from(full_packets).unwrap_or(0);
    let worker: Worker<u64> = Worker::new_lifo();
    let in_frame = AtomicBool::new(false);
    let packet_of_frame = AtomicU64::new(NOT_KEPT);
    let stop = AtomicBool::new(false);
    let barrier = Barrier::new(stealers + 1);
    let handles_of_stealers: Vec<_> = (0..stealers).map(|_| worker.stealer()).collect();
    std::thread::scope(|scope| {
        let (in_frame, packet_of_frame, stop, barrier) =
            (&in_frame, &packet_of_frame, &stop, &barrier);
        let thieves: Vec<_> = handles_of_stealers
            .into_iter()
            .map(|stealer| {
                scope.spawn(move || {
                    let _posed = platform::pose(Class::Interactive);
                    // The cost of the pair of reads around each steal, here, before the start.
                    let clock = steal_clock_gaps();
                    let class = platform::read_class();
                    // The time per steal of each packet, by outcome; at most one per packet.
                    let mut per_steal: [Vec<f64>; OUTCOMES] =
                        std::array::from_fn(|_| Vec::with_capacity(packets));
                    let mut attempts = [0_u64; OUTCOMES];
                    let mut sums = [Sum::default(); OUTCOMES];
                    let mut current = NOT_KEPT;
                    let mut stolen = 0_u64;
                    let mut flush =
                        |sums: &mut [Sum; OUTCOMES], per_steal: &mut [Vec<f64>; OUTCOMES]| {
                            for ((sum, into), attempted) in
                                sums.iter_mut().zip(per_steal.iter_mut()).zip(&mut attempts)
                            {
                                *attempted += sum.count;
                                sum.flush(into);
                            }
                        };
                    barrier.wait();
                    while !stop.load(Ordering::Acquire) {
                        if !in_frame.load(Ordering::Acquire) {
                            spin_loop();
                            continue;
                        }
                        let packet = packet_of_frame.load(Ordering::Relaxed);
                        if packet != current {
                            flush(&mut sums, &mut per_steal);
                            current = packet;
                        }
                        let start = Instant::now();
                        let outcome = stealer.steal();
                        let took = to_u64(start.elapsed().as_nanos());
                        let kind = match outcome {
                            Steal::Success(v) => {
                                black_box(v);
                                stolen += 1;
                                0
                            }
                            Steal::Empty => 1,
                            Steal::Retry => 2,
                        };
                        if current != NOT_KEPT {
                            sums[kind].add(took, 1);
                        }
                    }
                    flush(&mut sums, &mut per_steal);
                    (per_steal, attempts, stolen, class, clock)
                })
            })
            .collect();
        let owner = scope.spawn(move || {
            let _posed = platform::pose(Class::Interactive);
            // The cost of the pair of reads around the pushes and around the pops of a frame
            // (`end.duration_since(start)`, their form), here, before the start.
            let clock = clock_overhead();
            let class = platform::read_class();
            let kept = usize::try_from(frames_kept).unwrap_or(0);
            let (mut pushes, mut pops, mut allocated) = (
                Vec::with_capacity(packets),
                Vec::with_capacity(packets),
                Vec::with_capacity(kept),
            );
            let (mut push_sum, mut pop_sum) = (Sum::default(), Sum::default());
            let mut popped_total = 0_u64;
            // The frames kept that timed a pop, and the items they popped.
            let (mut pop_frames_kept, mut popped_kept) = (0_u64, 0_u64);
            barrier.wait();
            for frame in 0..warmup + frames {
                let keep = frame >= warmup && frame - warmup < frames_kept;
                let packet = if keep {
                    (frame - warmup) / frames_per_packet
                } else {
                    NOT_KEPT
                };
                packet_of_frame.store(packet, Ordering::Relaxed);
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
                    push_sum.add(to_u64(pushed.duration_since(start).as_nanos()), n);
                    // The stealers may have taken every item: no pop, nothing to time.
                    if popped > 0 {
                        pop_sum.add(to_u64(done.duration_since(pushed).as_nanos()), popped);
                        pop_frames_kept += 1;
                        popped_kept += popped;
                    }
                    allocated.push((after - before) as f64);
                    if (frame - warmup + 1).is_multiple_of(frames_per_packet) {
                        push_sum.flush(&mut pushes);
                        pop_sum.flush(&mut pops);
                    }
                }
            }
            stop.store(true, Ordering::Release);
            let frames_allocating = allocated.iter().filter(|a| **a > 0.0).count();
            let total_allocated: f64 = allocated.iter().sum();
            let result = json!({
                "owner_class_read": class,
                "owner_clock_overhead_ns": clock,
                "push_ns_per_item": summary(&mut pushes),
                "pop_ns_per_item": summary(&mut pops),
                "pop_frames_kept": pop_frames_kept,
                "popped_kept": popped_kept,
                "allocations_steady": {
                    "total": total_allocated,
                    "frames_with_allocations": frames_allocating,
                    "per_frame": summary(&mut allocated),
                },
                "popped_by_owner": popped_total,
            });
            (result, popped_total)
        });
        let (mut result, popped) = owner.join().unwrap_or((Value::Null, 0));
        let mut per_steal: [Vec<f64>; OUTCOMES] = Default::default();
        let mut attempts = [0_u64; OUTCOMES];
        let mut stolen = 0;
        let mut classes = Vec::new();
        let mut steal_clock = Vec::with_capacity(stealers * CLOCK_OVERHEAD_READS);
        for thief in thieves {
            if let Ok((values, attempted, count, class, clock)) = thief.join() {
                steal_clock.extend(clock);
                for (all, theirs) in per_steal.iter_mut().zip(values) {
                    all.extend(theirs);
                }
                for (all, theirs) in attempts.iter_mut().zip(attempted) {
                    *all += theirs;
                }
                stolen += count;
                classes.push(class);
            }
        }
        let [success, empty, retry] = &mut per_steal;
        result["items_per_frame"] = json!(n);
        result["frames"] = json!(frames);
        result["frames_kept"] = json!(frames_kept);
        result["frames_not_kept_after_the_last_full_packet"] = json!(frames - frames_kept);
        result["warmup_frames"] = json!(warmup);
        result["stealers"] = json!(stealers);
        result["frames_per_packet"] = json!(frames_per_packet);
        result["timing"] = json!(
            "per full packet of frames: the sum of the packet's timings divided by their count (per stealer for the steals); the statistics are over the packets; the cost of the clock is included here: one pair of reads per steal (steal_clock_overhead_ns, measured in every stealer), one per frame for the pushes and one per frame that popped for the pops (owner_clock_overhead_ns, measured in the owner)"
        );
        result["stealer_classes_read"] = json!(classes);
        result["steal_clock_overhead_ns"] = summary(&mut steal_clock);
        result["steal_success_ns"] = summary(success);
        result["steal_empty_ns"] = summary(empty);
        result["steal_retry_ns"] = summary(retry);
        result["steal_attempts_kept"] = json!({
            "success": attempts[0],
            "empty": attempts[1],
            "retry": attempts[2],
        });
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
    std::thread::scope(|scope| {
        let (consumed, ready, go) = (&consumed, &ready, &go);
        let makers: Vec<_> = (0..producers)
            .map(|k| {
                let count = share + u64::from(k == 0) * (items % producers as u64);
                scope.spawn(move || {
                    let _posed = platform::pose(Class::Interactive);
                    let (mut pushes, mut refusals, mut waits) =
                        (Histogram::new(), Histogram::new(), Histogram::new());
                    ready.wait();
                    wait_for(go);
                    for item in 0..count {
                        let first = Instant::now();
                        let mut start = first;
                        let mut refused = false;
                        loop {
                            let accepted = push(item);
                            let end = Instant::now();
                            let took = to_u64(end.duration_since(start).as_nanos());
                            if accepted {
                                pushes.record(took);
                                if refused {
                                    waits.record(to_u64(end.duration_since(first).as_nanos()));
                                }
                                break;
                            }
                            refusals.record(took);
                            refused = true;
                            spin_loop();
                            start = Instant::now();
                        }
                    }
                    (pushes, refusals, waits)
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
                        let took = to_u64(start.elapsed().as_nanos());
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
        let (mut pushes, mut refusals, mut waits) =
            (Histogram::new(), Histogram::new(), Histogram::new());
        let (mut got, mut empty, mut retry) =
            (Histogram::new(), Histogram::new(), Histogram::new());
        ready.wait();
        let before = allocations();
        let started = Instant::now();
        go.store(true, Ordering::Release);
        for maker in makers {
            if let Ok((p, r, w)) = maker.join() {
                pushes.merge(&p);
                refusals.merge(&r);
                waits.merge(&w);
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
        let allocated = allocations() - before;
        json!({
            "producers": producers,
            "consumers": consumers,
            "items": items,
            "seconds": seconds,
            "push_ns": pushes.summary(),
            "push_refused_full": refusals.count(),
            "push_refused_full_ns": refusals.summary(),
            "wait_for_room_ns": waits.summary(),
            "wait_for_room": "from the first try of an item that met a full queue to its accepted push; published, read by no rule",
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
        let result = worker_and_stealers(64, 22, 2, 2, 256);
        assert_eq!(result["every_item_taken_once"], true);
        // 256 items a packet: 4 frames of 64, 5 full packets of the 22 frames, 2 not kept.
        assert_eq!(result["frames_per_packet"], 4);
        assert_eq!(result["push_ns_per_item"]["count"], 5);
        assert_eq!(result["frames_kept"], 20);
        assert_eq!(result["frames_not_kept_after_the_last_full_packet"], 2);
        assert_eq!(result["allocations_steady"]["per_frame"]["count"], 20);
        // The cost of the clock, measured in each of the 2 stealers and in the owner.
        assert_eq!(
            result["steal_clock_overhead_ns"]["count"],
            2 * CLOCK_OVERHEAD_READS
        );
        assert_eq!(
            result["owner_clock_overhead_ns"]["count"],
            CLOCK_OVERHEAD_READS
        );
        assert_eq!(
            result["stealer_classes_read"].as_array().map(Vec::len),
            Some(2)
        );
        // The pops kept: at most one timed frame per frame kept, at most n items each.
        let frames = result["pop_frames_kept"].as_u64().unwrap_or(u64::MAX);
        let popped = result["popped_kept"].as_u64().unwrap_or(u64::MAX);
        assert!(frames <= 20 && popped <= 20 * 64 && popped >= frames);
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
