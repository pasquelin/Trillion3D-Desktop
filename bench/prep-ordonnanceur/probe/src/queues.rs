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
//! in a counted window), for the tail: a push refused by a full queue is counted apart, and so is
//! the wait for room of an item that met a full queue. The same timings are summed, on each
//! thread and for each outcome, over full packets of `packet-ops` operations at first (as C1 sums
//! its steals), whose means give the time per operation: alone, an operation shorter than a step
//! of the clock reads none or one. The packets of an outcome whose room fills (one that no count
//! bounds: a refusal, an empty, a retry) double at each fold of the room; the operations of a
//! packet at the end, and the size the threads are pooled at, are published
//! (`packet_operations_at_the_end`, `pooled_packet_operations`). The cost of a pair of reads is
//! measured in each of their threads too, and the step of the clock once for the part
//! (`clock_step`).
//!
//! C1 takes its frames in full packets: its times per push, per pop and per steal are sums over
//! a packet, divided by their count; the frames after the last full packet run and are not kept.
//! Each steal is timed alone, by its own pair of reads of the clock; a frame's pushes share one
//! pair, and its pops another. The cost of a pair is measured in each thread that times, at its
//! class, by one function for all (`stats::clock_gaps`), before the start, and published beside:
//! the bench's command subtracts its mean without the interruptions (`kept_mean`) before it draws
//! the thresholds.
//!
//! The series (C1 at each size, C2 and C3 at each count of producers) run in an order drawn from
//! the seed the bench's command gives.

use crate::fields;
use crate::participants;
use crate::platform::{self, Class};
use crate::stats::{
    CLOCK_OVERHEAD_READS, Histogram, allocations, clock_gaps, clock_overhead, clock_step,
    clock_summary, summary, to_u64,
};
use bench_runner::SplitMix64;
use bench_runner::arguments::Args;
use crossbeam_deque::{Injector, Steal, Worker};
use crossbeam_queue::ArrayQueue;
use serde_json::{Value, json};
use std::hint::{black_box, spin_loop};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub fn run(args: &Args) -> Result<Value, String> {
    let sizes: Vec<u64> = args.values(fields::SIZES)?;
    let frames: u64 = args.value(fields::FRAMES)?;
    let warmup: u64 = args.value(fields::WARMUP_FRAMES)?;
    let stealers: usize = args.value(fields::STEALERS)?;
    let producers: Vec<usize> = args.values(fields::PRODUCERS)?;
    let consumers: usize = args.value(fields::CONSUMERS)?;
    let items: u64 = args.value(fields::ITEMS)?;
    let capacity: usize = args.value(fields::CAPACITY)?;
    let packet_items: u64 = args.value(fields::PACKET_ITEMS)?;
    let packet_ops: u64 = args.value(fields::PACKET_OPS)?;
    let packet_room: usize = args.value(fields::PACKET_ROOM)?;
    let seed: u64 = args.value(fields::SEED)?;
    if producers.contains(&0) || consumers == 0 || capacity == 0 || frames == 0 {
        return Err("producers, consumers, capacity and frames must be positive".into());
    }
    if sizes.contains(&0) || packet_items == 0 || packet_ops == 0 {
        return Err("sizes, packet-items and packet-ops must be positive".into());
    }
    // Even and at least two, so that the room the result writes is the one used.
    if packet_room < 2 || !packet_room.is_multiple_of(2) {
        return Err("packet-room must be even, at least 2".into());
    }
    // The step of the clock, read once for the part, before any series.
    let step = clock_step();

    // Every series, in the order drawn from the seed.
    let mut series: Vec<Series> = sizes.iter().map(|&n| Series::C1(n)).collect();
    series.extend(producers.iter().map(|&p| Series::C2(p)));
    series.extend(producers.iter().map(|&p| Series::C3(p)));
    // C3 once more, its producers and consumers together no more than the processors given to the
    // process (read here, DEC-148), in the proportion of the most producers and the consumers
    // asked (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 6).
    // Not read: the series runs at one of each, and does not fit (no rule reads it).
    let processors = participants::logical_processors();
    let (fitting_producers, fitting_consumers) = fitting_threads(
        processors.unwrap_or(1),
        producers.iter().copied().max().unwrap_or(1),
        consumers,
    );
    series.push(Series::C3Fitting(fitting_producers, fitting_consumers));
    // One run of C3 on a bounded queue made for it, at `p` producers and `c` consumers.
    let array_queue = |p: usize, c: usize| {
        let bounded: ArrayQueue<u64> = ArrayQueue::new(capacity);
        shared_queue(
            p,
            c,
            items,
            packet_ops,
            packet_room,
            &|v| bounded.push(v).is_ok(),
            &|| bounded.pop().map_or(Got::Empty, Got::Item),
        )
    };
    SplitMix64::new(seed).shuffle(&mut series);
    let (mut c1, mut c2, mut c3) = (Vec::new(), Vec::new(), Vec::new());
    let mut c3_fitting = Value::Null;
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
                    packet_ops,
                    packet_room,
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
            Series::C3(p) => c3.push(array_queue(p, consumers)),
            Series::C3Fitting(p, c) => {
                // Its producers and consumers are those of its run.
                c3_fitting = json!({
                    fields::PROCESSORS: processors,
                    fields::FITS: processors.is_some_and(|n| p + c <= n),
                    fields::READING: "producers and consumers together no more than the processors given to the process, in the proportion of the most producers and the consumers asked (rounded to the nearest), at least one of each: on one processor the series does not fit (fits false) and no rule reads it",
                    fields::RUN: array_queue(p, c),
                });
            }
        }
    }
    Ok(json!({
        fields::C3_FITTING: c3_fitting,
        fields::ORDER_SEED: seed,
        fields::ORDER: ran,
        fields::CLOCK_STEP: step,
        "c1_packet_items": packet_items,
        "c2_c3_packet_operations": packet_ops,
        "c2_c3_unbounded_packet_room": packet_room,
        fields::C1_WORKER_AND_STEALERS: c1,
        fields::C2_INJECTOR: c2,
        fields::C3_ARRAY_QUEUE: { fields::CAPACITY: capacity, fields::RUNS: c3 },
    }))
}

/// One series of part C: C1 at a number of items per frame, C2 or C3 at a number of producers.
#[derive(Clone, Copy)]
enum Series {
    C1(u64),
    C2(usize),
    C3(usize),
    /// C3 at producers and consumers that fit the processors.
    C3Fitting(usize, usize),
}

impl Series {
    /// The series as the result lists the order: `C1 n=<items>`, `C2 p=<producers>`…
    fn name(self) -> String {
        match self {
            Series::C1(n) => format!("C1 n={n}"),
            Series::C2(p) => format!("C2 p={p}"),
            Series::C3(p) => format!("C3 p={p}"),
            Series::C3Fitting(p, c) => format!("C3 fitting p={p} c={c}"),
        }
    }
}

/// The producers and consumers of the fitting series of C3 on `processors`: together the
/// processors, the consumers in the proportion of `consumers` to `producers` plus `consumers`
/// (rounded to the nearest), the producers the rest, at least one of each (on one processor, one
/// of each: more than the processors, which the result says).
fn fitting_threads(processors: usize, producers: usize, consumers: usize) -> (usize, usize) {
    let total = processors.max(2);
    let asked = (producers + consumers).max(1);
    let nearest = (total * consumers + asked / 2) / asked;
    let fitting_consumers = nearest.clamp(1, total - 1);
    (total - fitting_consumers, fitting_consumers)
}

/// The packet of a frame not kept (warm-up, or after the last full packet): nothing it times is
/// kept.
const NOT_KEPT: u64 = u64::MAX;

/// The outcomes of a steal, as C1 counts them: success, empty, retry.
const OUTCOMES: usize = 3;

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

    /// The time per item of the packet, when it has any.
    fn per_item(&self) -> Option<f64> {
        (self.count > 0).then(|| self.nanoseconds as f64 / self.count as f64)
    }

    /// The time per item of the packet into `into` when it has any, then a new packet.
    fn flush(&mut self, into: &mut Vec<f64>) {
        into.extend(self.per_item());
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
                    let posed = platform::pose(Class::Interactive);
                    // The cost of the pair of reads around each steal, here, before the start.
                    let clock = clock_gaps();
                    let class = bench_runner::thread_class();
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
                    (per_steal, attempts, stolen, class, clock, posed)
                })
            })
            .collect();
        let owner = scope.spawn(move || {
            let posed = platform::pose(Class::Interactive);
            // The cost of the pair of reads around the pushes and around the pops of a frame
            // (`end.duration_since(start)`, their form), here, before the start.
            let clock = clock_overhead();
            let class = bench_runner::thread_class();
            let kept = usize::try_from(frames_kept).unwrap_or(0);
            let (mut pushes, mut pops, mut allocated) = (
                Vec::with_capacity(packets),
                Vec::with_capacity(packets),
                Vec::with_capacity(kept),
            );
            let (mut push_sum, mut pop_sum) = (Sum::default(), Sum::default());
            // The time per push plus the time per pop of each packet that has both: the series
            // whose spread gives the noise of their sum.
            let mut pushes_plus_pops = Vec::with_capacity(packets);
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
                        if let (Some(push), Some(pop)) = (push_sum.per_item(), pop_sum.per_item()) {
                            pushes_plus_pops.push(push + pop);
                        }
                        push_sum.flush(&mut pushes);
                        pop_sum.flush(&mut pops);
                    }
                }
            }
            stop.store(true, Ordering::Release);
            let frames_allocating = allocated.iter().filter(|a| **a > 0.0).count();
            let total_allocated: f64 = allocated.iter().sum();
            let result = json!({
                "owner_posed": posed,
                "owner_class_read": class,
                fields::OWNER_CLOCK_OVERHEAD_NS: clock,
                fields::PUSH_NS_PER_ITEM: summary(&mut pushes),
                fields::POP_NS_PER_ITEM: summary(&mut pops),
                fields::PUSH_PLUS_POP_NS_PER_ITEM: summary(&mut pushes_plus_pops),
                fields::POP_FRAMES_KEPT: pop_frames_kept,
                fields::POPPED_KEPT: popped_kept,
                fields::ALLOCATIONS_STEADY: {
                    "total": total_allocated,
                    fields::FRAMES_WITH_ALLOCATIONS: frames_allocating,
                    fields::PER_FRAME: summary(&mut allocated),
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
        // The poses of the owner and of every stealer; a thread lost gave none (a failure).
        let mut poses = vec![result["owner_posed"].clone()];
        for thief in thieves {
            let Ok((values, attempted, count, class, clock, posed)) = thief.join() else {
                poses.push(Value::Null);
                continue;
            };
            poses.push(posed);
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
        let [success, empty, retry] = &mut per_steal;
        result[fields::POSE_FAILURES] = json!(platform::pose_failures(&poses));
        result[fields::ITEMS_PER_FRAME] = json!(n);
        result[fields::FRAMES] = json!(frames);
        result["frames_kept"] = json!(frames_kept);
        result["frames_not_kept_after_the_last_full_packet"] = json!(frames - frames_kept);
        result["warmup_frames"] = json!(warmup);
        result[fields::STEALERS] = json!(stealers);
        result["frames_per_packet"] = json!(frames_per_packet);
        result["timing"] = json!(
            "per full packet of frames: the sum of the packet's timings divided by their count (per stealer for the steals); the statistics are over the packets; the cost of the clock is included here: one pair of reads per steal (steal_clock_overhead_ns, measured in every stealer), one per frame for the pushes and one per frame that popped for the pops (owner_clock_overhead_ns, measured in the owner)"
        );
        result["stealer_classes_read"] = json!(classes);
        result[fields::STEAL_CLOCK_OVERHEAD_NS] = clock_summary(&mut steal_clock);
        result[fields::STEAL_SUCCESS_NS] = summary(success);
        result["steal_empty_ns"] = summary(empty);
        result["steal_retry_ns"] = summary(retry);
        result["steal_attempts_kept"] = json!({
            "success": attempts[0],
            "empty": attempts[1],
            "retry": attempts[2],
        });
        result["stolen"] = json!(stolen);
        result[fields::EVERY_ITEM_TAKEN_ONCE] = json!(popped + stolen == n * (warmup + frames));
        result
    })
}

fn wait_for(gate: &AtomicBool) {
    while !gate.load(Ordering::Acquire) {
        spin_loop();
    }
}

/// What a consumer got from a shared queue, or a thief from a work-stealing one (C4, C5).
pub enum Got {
    Item(u64),
    Empty,
    Retry,
}

/// The time per operation of one outcome on one thread, over full packets of operations of that
/// outcome: each operation is still timed alone, its timing added to the packet, and the
/// packet's mean kept once it is full; the operations after the last full packet are not kept. A
/// timing alone of an operation shorter than a step of the clock reads none or one; their mean
/// over a packet reads what a timing alone cannot (each carries one pair of reads of the clock,
/// measured apart in the same thread). The room for the means is made before the counted window
/// and never grows, so that nothing allocates in the window: when it is full, the means are
/// folded two by two in place (each the mean of two packets) and the packets that follow are
/// twice as long, so that the means kept cover the whole series, every operation with the same
/// weight, however long the series (a refusal, an empty or a retry may outnumber the items by
/// far). The room is even, at least two, so that every mean folds with another.
struct Packets {
    /// The operations of a packet now: the first size, doubled at each fold.
    size: u64,
    packet: Sum,
    means: Vec<f64>,
    room: usize,
}

impl Packets {
    fn new(size: u64, room: usize) -> Packets {
        // Even, at least two.
        let room = room.max(2).next_multiple_of(2);
        Packets {
            size,
            packet: Sum::default(),
            means: Vec::with_capacity(room),
            room,
        }
    }

    fn add(&mut self, nanoseconds: u64) {
        self.packet.add(nanoseconds, 1);
        if self.packet.count == self.size {
            // Under the room, which is folded as soon as it is full: no allocation.
            self.packet.flush(&mut self.means);
            if self.means.len() == self.room {
                self.fold();
            }
        }
    }

    /// Each pair of means made one, in place, and the packets that follow twice as long.
    fn fold(&mut self) {
        let half = self.means.len() / 2;
        for i in 0..half {
            self.means[i] = (self.means[2 * i] + self.means[2 * i + 1]) / 2.0;
        }
        self.means.truncate(half);
        self.size = self.size.saturating_mul(2);
    }
}

/// The packets of one outcome from every thread that timed it: the statistics of their means,
/// the operations of a packet at the end of the series (the first size, or a multiple of it after
/// folds; the least and the most over the threads that kept a mean of it, null when none did),
/// and the median less `clock`, the mean cost of a pair of reads in those threads (`kept_mean`).
/// Before the means are put together, every thread is folded up to the most operations a packet
/// reached on any of them, so that each mean pooled weighs the same number of operations: exact,
/// as every size is the first one times a power of two; a fold of an odd number of means leaves
/// its last one out (`orphan_means_left_out`, at most one per fold of a thread, of sizes that
/// differ; their operations, `orphan_operations_left_out`: per thread, fewer than one packet of
/// the size pooled).
fn per_operation(packets: &mut [Packets], clock: Option<f64>) -> Value {
    // Over the threads that kept a mean of this outcome only: a thread that never met it says
    // nothing of its packets (none: null).
    let met = || {
        packets
            .iter()
            .filter(|p| !p.means.is_empty())
            .map(|p| p.size)
    };
    let (least, most) = (met().min(), met().max());
    let (mut orphans, mut orphan_operations) = (0_usize, 0_u64);
    if let Some(most) = most {
        for thread in packets.iter_mut() {
            while thread.size < most {
                let odd = thread.means.len() % 2;
                orphans += odd;
                orphan_operations += odd as u64 * thread.size;
                thread.fold();
            }
        }
    }
    let mut means: Vec<f64> = packets.iter_mut().flat_map(|p| p.means.drain(..)).collect();
    let figures = summary(&mut means);
    let less = figures[fields::P50].as_f64().zip(clock).map(|(m, k)| m - k);
    json!({
        fields::PER_PACKET_NS: figures,
        fields::P50_LESS_THE_CLOCK_NS: less,
        "packet_operations_at_the_end": { "least": least, "most": most },
        "pooled_packet_operations": most,
        "orphan_means_left_out": orphans,
        "orphan_operations_left_out": orphan_operations,
    })
}

/// The packets of each thread, regrouped by outcome: the packets of every thread for each.
fn by_outcome<const KINDS: usize>(threads: Vec<[Packets; KINDS]>) -> [Vec<Packets>; KINDS] {
    let mut all: [Vec<Packets>; KINDS] = std::array::from_fn(|_| Vec::with_capacity(threads.len()));
    for packets in threads {
        for (outcome, one) in all.iter_mut().zip(packets) {
            outcome.push(one);
        }
    }
    all
}

/// What one producer of C2 or C3 measured: its histograms (accepted, refused, wait for room),
/// its packets (accepted, refused), the gaps of its pairs of reads of the clock, and its pose.
type Producer = ([Histogram; 3], [Packets; 2], Vec<f64>, Value);
/// What one consumer measured: its histograms and its packets (item, empty, retry), the gaps of
/// its pairs of reads, and its pose.
type Consumer = ([Histogram; 3], [Packets; 3], Vec<f64>, Value);

/// The room of means of a thread for `operations` at most, in packets of `packet_ops`: one per
/// full packet, and one more.
fn room_for(operations: u64, packet_ops: u64) -> usize {
    usize::try_from(operations / packet_ops + 1).unwrap_or(usize::MAX)
}

/// C2 or C3: `producers` push `items` in all, `consumers` take them all; the time per operation
/// over full packets of `packet_ops` operations of one outcome on one thread. The room of means
/// of an outcome whose count is bounded is what its bound makes: a producer's pushes, its share
/// of the items; a consumer's items, all the items. That of an outcome not bounded (a refused
/// push, an empty or a retried pop) is `unbounded_room`, folded when full.
fn shared_queue(
    producers: usize,
    consumers: usize,
    items: u64,
    packet_ops: u64,
    unbounded_room: usize,
    push: &(dyn Fn(u64) -> bool + Sync),
    pop: &(dyn Fn() -> Got + Sync),
) -> Value {
    let consumed = AtomicU64::new(0);
    // Every thread makes its histograms and its packets, measures the cost of a pair of reads of
    // the clock and poses its class, then meets the others at `ready`; the allocations are read
    // after `ready` and before `go`, a gate of one atomic value (a lock met for the first time
    // there could allocate in the counted window).
    let ready = Barrier::new(producers + consumers + 1);
    let go = AtomicBool::new(false);
    let share = items / producers as u64;
    // A consumer takes at most every item.
    let items_room = room_for(items, packet_ops);
    std::thread::scope(|scope| {
        let (consumed, ready, go) = (&consumed, &ready, &go);
        let makers: Vec<_> = (0..producers)
            .map(|k| {
                let count = share + u64::from(k == 0) * (items % producers as u64);
                scope.spawn(move || -> Producer {
                    let posed = platform::pose(Class::Interactive);
                    let clock = clock_gaps();
                    let (mut pushes, mut refusals, mut waits) =
                        (Histogram::new(), Histogram::new(), Histogram::new());
                    // This producer pushes `count` items, and is refused any number of times.
                    let (mut push_packets, mut refusal_packets) = (
                        Packets::new(packet_ops, room_for(count, packet_ops)),
                        Packets::new(packet_ops, unbounded_room),
                    );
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
                                push_packets.add(took);
                                if refused {
                                    waits.record(to_u64(end.duration_since(first).as_nanos()));
                                }
                                break;
                            }
                            refusals.record(took);
                            refusal_packets.add(took);
                            refused = true;
                            spin_loop();
                            start = Instant::now();
                        }
                    }
                    (
                        [pushes, refusals, waits],
                        [push_packets, refusal_packets],
                        clock,
                        posed,
                    )
                })
            })
            .collect();
        let takers: Vec<_> = (0..consumers)
            .map(|_| {
                scope.spawn(move || -> Consumer {
                    let posed = platform::pose(Class::Interactive);
                    let clock = clock_gaps();
                    let (mut got, mut empty, mut retry) =
                        (Histogram::new(), Histogram::new(), Histogram::new());
                    // Items: at most all; empties and retries: any number.
                    let mut packets: [Packets; 3] = [
                        Packets::new(packet_ops, items_room),
                        Packets::new(packet_ops, unbounded_room),
                        Packets::new(packet_ops, unbounded_room),
                    ];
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
                                packets[0].add(took);
                                consumed.fetch_add(1, Ordering::Relaxed);
                            }
                            Got::Empty => {
                                empty.record(took);
                                packets[1].add(took);
                            }
                            Got::Retry => {
                                retry.record(took);
                                packets[2].add(took);
                            }
                        }
                    }
                    ([got, empty, retry], packets, clock, posed)
                })
            })
            .collect();
        // The histograms the results are merged into, and the room for what each thread gives
        // back, made before the count starts.
        let (mut pushes, mut refusals, mut waits) =
            (Histogram::new(), Histogram::new(), Histogram::new());
        let (mut got, mut empty, mut retry) =
            (Histogram::new(), Histogram::new(), Histogram::new());
        let mut producer_packets: Vec<[Packets; 2]> = Vec::with_capacity(producers);
        let mut consumer_packets: Vec<[Packets; 3]> = Vec::with_capacity(consumers);
        let mut producer_clock: Vec<Vec<f64>> = Vec::with_capacity(producers);
        let mut consumer_clock: Vec<Vec<f64>> = Vec::with_capacity(consumers);
        let mut poses: Vec<Value> = Vec::with_capacity(producers + consumers);
        ready.wait();
        let before = allocations();
        let started = Instant::now();
        go.store(true, Ordering::Release);
        // A thread lost (it panicked, in a build that unwinds: the release build aborts) gave no
        // pose back: `null`, a failure.
        for maker in makers {
            let Ok(([p, r, w], packets, clock, posed)) = maker.join() else {
                poses.push(Value::Null);
                continue;
            };
            pushes.merge(&p);
            refusals.merge(&r);
            waits.merge(&w);
            producer_packets.push(packets);
            producer_clock.push(clock);
            poses.push(posed);
        }
        for taker in takers {
            let Ok(([g, e, r], packets, clock, posed)) = taker.join() else {
                poses.push(Value::Null);
                continue;
            };
            got.merge(&g);
            empty.merge(&e);
            retry.merge(&r);
            consumer_packets.push(packets);
            consumer_clock.push(clock);
            poses.push(posed);
        }
        let seconds = started.elapsed().as_secs_f64();
        // Every histogram and every room was made before `ready`: none is counted. The joins,
        // the merges and the pushes into the rooms after allocate nothing.
        let allocated = allocations() - before;
        let mut producer_clock: Vec<f64> = producer_clock.concat();
        let mut consumer_clock: Vec<f64> = consumer_clock.concat();
        let producer_clock = clock_summary(&mut producer_clock);
        let consumer_clock = clock_summary(&mut consumer_clock);
        let (push_clock, pop_clock) = (
            producer_clock[fields::KEPT_MEAN].as_f64(),
            consumer_clock[fields::KEPT_MEAN].as_f64(),
        );
        let [mut pushed, mut refused] = by_outcome(producer_packets);
        let [mut items_got, mut empties, mut retries] = by_outcome(consumer_packets);
        json!({
            fields::PRODUCERS: producers,
            fields::CONSUMERS: consumers,
            fields::ITEMS: items,
            fields::SECONDS: seconds,
            fields::POSE_FAILURES: platform::pose_failures(&poses),
            fields::PUSH_NS: pushes.summary(),
            "push_refused_full": refusals.count(),
            "push_refused_full_ns": refusals.summary(),
            "wait_for_room_ns": waits.summary(),
            "wait_for_room": "from the first try of an item that met a full queue to its accepted push, the bench's own work between two tries included (each refusal recorded in its histogram and its packet, and a fold of the room of the refusals' packets), the same for C2 and C3; published, read by no rule",
            fields::POP_ITEM_NS: got.summary(),
            "pop_empty_ns": empty.summary(),
            "pop_retry_ns": retry.summary(),
            "packet_operations": packet_ops,
            fields::PER_OPERATION: {
                fields::PUSH: per_operation(&mut pushed, push_clock),
                "push_refused_full": per_operation(&mut refused, push_clock),
                fields::POP_ITEM: per_operation(&mut items_got, pop_clock),
                "pop_empty": per_operation(&mut empties, pop_clock),
                "pop_retry": per_operation(&mut retries, pop_clock),
            },
            "producer_clock_overhead_ns": producer_clock,
            "consumer_clock_overhead_ns": consumer_clock,
            "timing": "each operation timed alone by its own pair of reads of the clock: the histograms (push_ns, pop_item_ns…) are of single operations, multiples of a step of the clock (the part's clock_step), and give the tail; per_operation sums the same timings, on each thread and for each outcome, over full packets of packet_operations operations at first, the packets of an outcome whose room fills (refusals, empties, retries) doubling at each fold of the room (per_operation.<outcome>.packet_operations_at_the_end), every thread folded to the largest size before the means are pooled (pooled_packet_operations), and gives the statistics of the packets' means, each carrying one pair of reads (producer_clock_overhead_ns, consumer_clock_overhead_ns, measured in every thread), the median also given less its mean (p50_less_the_clock_ns); the operations after the last full packet of a thread are not kept",
            fields::ALLOCATIONS_PER_1000_ITEMS: allocated as f64 * 1000.0 / items as f64,
            "every_item_taken": got.count() == items,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fitting_series_of_c3_holds_in_the_processors() {
        // 12 processors, 12 producers and 8 consumers asked: 4.8 consumers, 5 to the nearest.
        assert_eq!(fitting_threads(12, 12, 8), (7, 5));
        assert_eq!(fitting_threads(4, 12, 8), (2, 2));
        assert_eq!(fitting_threads(64, 12, 8), (38, 26));
        for processors in 2..=256 {
            let (p, c) = fitting_threads(processors, 12, 8);
            assert!(p >= 1 && c >= 1 && p + c == processors, "{processors}");
        }
        // One processor: one of each, the least a queue shared needs, more than the processors.
        assert_eq!(fitting_threads(1, 12, 8), (1, 1));
    }

    #[test]
    fn c1_takes_every_item_once() {
        let result = worker_and_stealers(64, 22, 2, 2, 256);
        assert_eq!(result["every_item_taken_once"], true);
        // The owner and the 2 stealers posed their class.
        assert_eq!(result["pose_failures"], 0);
        // 256 items a packet: 4 frames of 64, 5 full packets of the 22 frames, 2 not kept.
        assert_eq!(result["frames_per_packet"], 4);
        assert_eq!(result["push_ns_per_item"]["count"], 5);
        // The sum of a push and a pop per packet, for each packet that popped.
        let sums = result["push_plus_pop_ns_per_item"]["count"].as_u64();
        assert!(sums.is_some_and(|n| n <= 5), "{sums:?}");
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
    fn c2_and_c3_take_every_item_and_time_them_in_packets() {
        let injector: Injector<u64> = Injector::new();
        let r = shared_queue(
            2,
            2,
            1000,
            100,
            64,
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
        assert_eq!(r["pose_failures"], 0);
        // 500 pushes on each of the 2 producers: 5 full packets of 100 each, every push timed
        // alone in the histogram beside.
        assert_eq!(r["per_operation"]["push"]["per_packet_ns"]["count"], 10);
        assert_eq!(r["push_ns"]["count"], 1000);
        // 1 000 items taken by 2 consumers: at most 10 full packets, at least 9 (one consumer's
        // last packet may not be full).
        let taken = r["per_operation"]["pop_item"]["per_packet_ns"]["count"].as_u64();
        assert!(taken.is_some_and(|t| (9..=10).contains(&t)), "{taken:?}");
        // The cost of the clock, measured in every thread, taken off the median.
        assert_eq!(
            r["producer_clock_overhead_ns"]["count"],
            2 * CLOCK_OVERHEAD_READS
        );
        assert_eq!(
            r["consumer_clock_overhead_ns"]["count"],
            2 * CLOCK_OVERHEAD_READS
        );
        let push = &r["per_operation"]["push"];
        let less = push["p50_less_the_clock_ns"].as_f64().unwrap_or(f64::NAN);
        let p50 = push["per_packet_ns"]["p50"].as_f64().unwrap_or(f64::NAN);
        let clock = r["producer_clock_overhead_ns"]["kept_mean"]
            .as_f64()
            .unwrap_or(f64::NAN);
        assert!((p50 - clock - less).abs() < 1e-9);
        let bounded: ArrayQueue<u64> = ArrayQueue::new(8);
        let r = shared_queue(3, 2, 1000, 100, 64, &|v| bounded.push(v).is_ok(), &|| {
            bounded.pop().map_or(Got::Empty, Got::Item)
        });
        assert_eq!(r["every_item_taken"], true);
        assert_eq!(r["packet_operations"], 100);
        // Packets of one operation: each producer's pushes have the room of its share (500 of
        // 1 000), never folded; refusals, of no bound, fold within a room of 4.
        let bounded: ArrayQueue<u64> = ArrayQueue::new(8);
        let r = shared_queue(2, 2, 1000, 1, 4, &|v| bounded.push(v).is_ok(), &|| {
            bounded.pop().map_or(Got::Empty, Got::Item)
        });
        let push = &r["per_operation"]["push"];
        assert_eq!(push["per_packet_ns"]["count"], 1000);
        assert_eq!(
            push["packet_operations_at_the_end"],
            json!({ "least": 1, "most": 1 })
        );
        let empties = &r["per_operation"]["pop_empty"]["per_packet_ns"]["count"];
        assert!(empties.as_u64().is_some_and(|n| n <= 2 * 4), "{empties}");
    }

    #[test]
    fn a_packet_is_the_mean_of_its_operations_and_never_outgrows_its_room() {
        // Timings of none or one step of 41.67 ns: one in four reads a step. Alone, the median
        // reads 0; over packets of 100, each mean reads the quarter of a step.
        let mut packets = Packets::new(100, 4);
        for i in 0..250_u64 {
            packets.add(if i % 4 == 0 { 42 } else { 0 });
        }
        // The third packet is not full: not kept.
        assert_eq!(packets.means, vec![10.5, 10.5]);
        let v = per_operation(&mut [packets], Some(0.5));
        assert_eq!(v["per_packet_ns"]["p50"], 10.5);
        assert_eq!(v["p50_less_the_clock_ns"], 10.0);
        assert_eq!(v["packet_operations_at_the_end"]["most"], 100);
        // Twelve packets and a half, three times the room of 4: it folds, it never grows, and
        // its means still read the quarter of a step.
        let mut packets = Packets::new(100, 4);
        for i in 0..1_250_u64 {
            packets.add(if i % 4 == 0 { 42 } else { 0 });
            assert!(packets.means.len() < packets.room);
            assert_eq!(packets.means.capacity(), 4);
        }
        assert_eq!(packets.size, 400);
        assert_eq!(packets.means, vec![10.5, 10.5, 10.5]);
    }

    #[test]
    fn threads_folded_apart_are_pooled_at_one_size_of_packet() {
        // Three threads, a room of 4: 16 operations of 10 ns (folded to packets of 8, 2 means),
        // 8 of 100 ns (packets of 4, 2 means), 12 of 50 ns (packets of 4, 3 means).
        let thread = |count: u64, value: u64| {
            let mut packets = Packets::new(1, 4);
            for _ in 0..count {
                packets.add(value);
            }
            packets
        };
        let mut threads = [thread(16, 10), thread(8, 100), thread(12, 50)];
        assert_eq!(threads.each_ref().map(|t| t.size), [8, 4, 4]);
        let v = per_operation(&mut threads, None);
        // Each folded to packets of 8: 10, 10, 100 and 50, the third thread's last mean left
        // out (an odd fold). Pooled as they were, the means of 10 would weigh half of the others.
        assert_eq!(v["pooled_packet_operations"], 8);
        assert_eq!(v["orphan_means_left_out"], 1);
        // That mean was of a packet of 4 operations.
        assert_eq!(v["orphan_operations_left_out"], 4);
        assert_eq!(v["per_packet_ns"]["count"], 4);
        assert_eq!(v["per_packet_ns"]["mean"], 42.5);
        assert_eq!(
            v["packet_operations_at_the_end"],
            json!({ "least": 4, "most": 8 })
        );
    }

    /// The mean of the means of `packets`, each of the same weight.
    fn mean_of(packets: &Packets) -> f64 {
        packets.means.iter().sum::<f64>() / packets.means.len() as f64
    }

    #[test]
    fn a_series_longer_than_the_room_is_covered_whole_by_folding() {
        // A ramp of 64 operations, 16 times a room of 4 packets of 1: the means kept are those of
        // the whole series (31.5), not of its first packets (1.5).
        let mut packets = Packets::new(1, 4);
        for i in 0..64_u64 {
            packets.add(i);
        }
        assert_eq!(packets.means, vec![15.5, 47.5]);
        assert!((mean_of(&packets) - 31.5).abs() < 1e-12);
        assert_eq!(packets.size, 32);
        assert_eq!(packets.means.capacity(), 4);
        // Ten times the room: every operation but those of the last packet, not full, each with
        // the same weight (the mean of the first 96 of 100: 47.5).
        let mut packets = Packets::new(1, 10);
        for i in 0..100_u64 {
            packets.add(i);
        }
        assert_eq!(packets.size, 16);
        assert_eq!(packets.means.len(), 6);
        assert!((mean_of(&packets) - 47.5).abs() < 1e-12);
        assert_eq!(packets.means.capacity(), 10);
        // A thread that never met the outcome says nothing of its packets.
        let v = per_operation(&mut [packets, Packets::new(1, 10)], None);
        assert_eq!(
            v["packet_operations_at_the_end"],
            json!({ "least": 16, "most": 16 })
        );
        let v = per_operation(&mut [Packets::new(1000, 10), Packets::new(1000, 10)], None);
        assert_eq!(v["per_packet_ns"]["count"], 0);
        assert_eq!(
            v["packet_operations_at_the_end"],
            json!({ "least": null, "most": null })
        );
        assert_eq!(v["pooled_packet_operations"], Value::Null);
        // The room of an outcome whose count is bounded: one per full packet, and one more.
        assert_eq!(room_for(1_000, 100), 11);
        assert_eq!(room_for(99, 100), 1);
        // An odd room is made even, and at least two.
        assert_eq!(Packets::new(1, 3).room, 4);
        assert_eq!(Packets::new(1, 0).room, 2);
    }
}
