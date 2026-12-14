//! Parts C4 and C5, the second pass of part C (the demand, « C4 et C5 »): work-stealing queues on
//! the engine's real load and on millions of tiny tasks.
//!
//! The forms: `crossbeam-deque` (the deque of Chase and Lev, whose buffer grows and shrinks:
//! `Worker`, `Stealer`) and `st3` (a work-stealing queue of fixed capacity, made once, before the
//! frames). No block-based queue is published in Rust (README.md, « Parties C4 et C5 »): none
//! here, and no queue written by the bench.
//!
//! - C4, few tasks: each frame, each participant receives a range of `blocks` blocks and cuts it
//!   in two at each take (it pushes the upper half and keeps the lower), down to one block; a
//!   block costs the computation of D1 on one chunk (`pools::one_chunk`); a participant out of
//!   work steals from the others, one entry, an upper half, at a time. A queue never holds more
//!   than ⌈log₂ blocks⌉ entries.
//! - C5, millions of tiny tasks, two ways: one owner pushes every task of a frame, then takes
//!   back what is left, while every other participant steals from it (`one-owner`); then each
//!   participant pushes its share and takes it back while the others steal, and steals in turn
//!   once its own is done (`every-owner`).
//!
//! Every participant is a fresh thread posed interactive; participant 0 also drives the frames.
//! The frames kept alternate: one is timed whole (the frame time, no other read of the clock in
//! it), the next times its operations (C4: each push, pop and steal alone; C5: the run of the
//! pushes and the run of the pops of a participant by one pair of reads each, each steal alone),
//! so that the reads of the clock do not weigh on the frame times. The time per operation is,
//! for each participant and each frame that timed it, the sum of its timings divided by its
//! count, and also less the mean cost of a pair of reads of the clock measured in that thread
//! before the start (`stats::clock_gaps`, interruptions left out). The allocations are those of
//! the whole process in each frame kept. The series run in an order drawn from the seed.

use crate::fields;
use crate::participants::Machine;
use crate::platform::{self, Class};
use crate::pools;
use crate::queues::Got;
use crate::stats::{allocations, clock_gaps, clock_summary, summary, to_u64};
use bench_runner::SplitMix64;
use bench_runner::arguments::Args;
use serde_json::{Value, json};
use std::hint::{black_box, spin_loop};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

/// A form of work-stealing queue, by the library that holds it.
trait Form {
    /// The name of the form in the bench's settings and results.
    const NAME: &'static str;
    /// The owner's side: push and pop.
    type Owner: Send;
    /// The thieves' side, shared.
    type Thief: Send + Sync;
    /// A queue for at most `capacity` items (a form that grows reads nothing of it).
    fn owner(capacity: usize) -> Self::Owner;
    fn thief(owner: &Self::Owner) -> Self::Thief;
    /// Whether the queue took the item (a queue of fixed capacity refuses one when full).
    fn push(owner: &Self::Owner, item: u64) -> bool;
    fn pop(owner: &Self::Owner) -> Option<u64>;
    /// One item stolen from `thief`'s queue; `own` is the thief's own queue, where a form that
    /// steals into a queue would move the items it takes past the one it returns (none here).
    fn steal(thief: &Self::Thief, own: &Self::Owner) -> Got;
    /// What a participant does once on its thread before the first frame, so that a frame never
    /// pays the form's first use on a thread (nothing for most forms).
    fn prime(_own_thief: &Self::Thief) {}
}

/// The deque of Chase and Lev, `crossbeam-deque` 0.8.8: its buffer grows when full and shrinks
/// when a quarter full (read in its source), from 64 items.
struct ChaseLev;

impl Form for ChaseLev {
    const NAME: &'static str = fields::CROSSBEAM_DEQUE;
    type Owner = crossbeam_deque::Worker<u64>;
    type Thief = crossbeam_deque::Stealer<u64>;

    fn owner(_capacity: usize) -> Self::Owner {
        crossbeam_deque::Worker::new_lifo()
    }

    fn thief(owner: &Self::Owner) -> Self::Thief {
        owner.stealer()
    }

    fn push(owner: &Self::Owner, item: u64) -> bool {
        owner.push(item);
        true
    }

    fn pop(owner: &Self::Owner) -> Option<u64> {
        owner.pop()
    }

    fn steal(thief: &Self::Thief, _own: &Self::Owner) -> Got {
        match thief.steal() {
            crossbeam_deque::Steal::Success(item) => Got::Item(item),
            crossbeam_deque::Steal::Empty => Got::Empty,
            crossbeam_deque::Steal::Retry => Got::Retry,
        }
    }

    /// A steal from its own queue, empty: the thread registers with the collector of
    /// `crossbeam-epoch` there, an allocation that a frame kept would otherwise carry when the
    /// warm-up frames are set to 0.
    fn prime(own_thief: &Self::Thief) {
        black_box(own_thief.steal().is_empty());
    }
}

/// A work-stealing queue of fixed capacity, `st3` 0.4.1 (its LIFO form, as the engine's local
/// queue): its buffer is made once, its capacity the power of two at or above the one asked. A
/// steal takes one item (`steal_and_pop` with a count of 1), as `crossbeam-deque` does.
struct FixedCapacity;

impl Form for FixedCapacity {
    const NAME: &'static str = fields::ST3;
    type Owner = st3::lifo::Worker<u64>;
    type Thief = st3::lifo::Stealer<u64>;

    fn owner(capacity: usize) -> Self::Owner {
        st3::lifo::Worker::new(capacity.max(1))
    }

    fn thief(owner: &Self::Owner) -> Self::Thief {
        owner.stealer()
    }

    fn push(owner: &Self::Owner, item: u64) -> bool {
        owner.push(item).is_ok()
    }

    fn pop(owner: &Self::Owner) -> Option<u64> {
        owner.pop()
    }

    fn steal(thief: &Self::Thief, own: &Self::Owner) -> Got {
        match thief.steal_and_pop(own, |_| 1) {
            Ok((item, _)) => Got::Item(item),
            Err(st3::StealError::Empty) => Got::Empty,
            Err(st3::StealError::Busy) => Got::Retry,
        }
    }
}

/// The forms, by name.
const FORMS: [&str; 2] = [ChaseLev::NAME, FixedCapacity::NAME];

/// The most tasks of a frame of C5: the capacity of a queue of fixed capacity is a power of two
/// at most 2^31 in `st3` (read in its source), which panics past it; the bench's command declares the same most.
const MOST_TASKS: u64 = 1 << 31;

/// The ways C5 runs.
const ONE_OWNER: &str = "one-owner";
const EVERY_OWNER: &str = "every-owner";

/// The operations counted and timed.
const PUSH: usize = 0;
const PUSH_REFUSED: usize = 1;
const POP: usize = 2;
const STEAL_SUCCESS: usize = 3;
const STEAL_EMPTY: usize = 4;
const STEAL_RETRY: usize = 5;
const KINDS: usize = 6;
const KIND_NAMES: [&str; KINDS] = [
    fields::PUSH,
    "push_refused_full",
    fields::POP,
    fields::STEAL_SUCCESS,
    fields::STEAL_EMPTY,
    "steal_retry",
];

/// The load of a series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    /// C4 at a number of blocks per participant.
    FewTasks(u32),
    /// C5, one owner, at a number of tasks per frame.
    OneOwner(u64),
    /// C5, every participant an owner of its share.
    EveryOwner(u64),
}

impl Load {
    /// The way C5 runs, none for C4.
    fn way(self) -> Option<&'static str> {
        match self {
            Load::FewTasks(_) => None,
            Load::OneOwner(_) => Some(ONE_OWNER),
            Load::EveryOwner(_) => Some(EVERY_OWNER),
        }
    }
}

/// One series: a form, a load, a participant count.
#[derive(Clone, Copy)]
struct Series {
    form: &'static str,
    load: Load,
    participants: usize,
}

impl Series {
    fn name(&self) -> String {
        match self.load {
            Load::FewTasks(b) => format!("C4 {} B={b} p={}", self.form, self.participants),
            Load::OneOwner(_) | Load::EveryOwner(_) => format!(
                "C5 {} {} p={}",
                self.form,
                self.load.way().unwrap_or_default(),
                self.participants
            ),
        }
    }
}

/// What every series shares.
#[derive(Clone, Copy)]
struct Shape {
    frames: u64,
    warmup: u64,
    chunk_len: usize,
    fmas: u32,
}

/// The state the participants of a series share. Participant 0 sets the frame's flags and
/// resets the counters before it moves `generation`; the others read them after they see it
/// move, and touch nothing once they have counted themselves `finished`.
#[derive(Default)]
struct Shared {
    generation: AtomicU64,
    stop: AtomicBool,
    /// Whether the frame is kept, and whether it times its operations.
    kept: AtomicBool,
    timed: AtomicBool,
    /// The participants done with the frame.
    finished: AtomicUsize,
    /// C4: the blocks done, added by each participant when it runs out of work of its own.
    done: AtomicU64,
    /// C5: the participants done with their pushes.
    pushers_done: AtomicUsize,
}

/// The timings of one operation in one frame on one thread.
#[derive(Clone, Copy, Default)]
struct Sum {
    nanoseconds: u64,
    count: u64,
    /// The pairs of reads of the clock the timings carry.
    pairs: u64,
}

/// What one participant counts and times.
struct Tally {
    /// This frame's timings, by operation.
    sums: [Sum; KINDS],
    /// For each frame that timed an operation: the time per operation, with the clock, and less
    /// the mean cost of the pairs of reads it carries.
    with_clock: [Vec<f64>; KINDS],
    less_clock: [Vec<f64>; KINDS],
    /// The operations of the frames kept that time their operations.
    attempts: [u64; KINDS],
    /// This thread's mean cost of a pair of reads of the clock, interruptions left out.
    clock_ns: f64,
    /// Whether this frame is kept and times its operations.
    timed: bool,
}

impl Tally {
    /// Room for `timed_frames` frames that time their operations: nothing grows in a frame.
    fn new(timed_frames: usize, clock_ns: f64) -> Tally {
        Tally {
            sums: [Sum::default(); KINDS],
            with_clock: std::array::from_fn(|_| Vec::with_capacity(timed_frames)),
            less_clock: std::array::from_fn(|_| Vec::with_capacity(timed_frames)),
            attempts: [0; KINDS],
            clock_ns,
            timed: false,
        }
    }

    fn begin(&mut self, shared: &Shared) {
        self.timed = shared.kept.load(Ordering::Relaxed) && shared.timed.load(Ordering::Relaxed);
    }

    /// `count` operations of `kind`, `took` by one pair of reads: counted and timed only in the
    /// frames kept that time their operations (those timed whole count nothing).
    fn record(&mut self, kind: usize, count: u64, took: Option<Instant>) {
        if !self.timed {
            return;
        }
        self.attempts[kind] += count;
        if let Some(start) = took {
            let sum = &mut self.sums[kind];
            sum.nanoseconds += to_u64(start.elapsed().as_nanos());
            sum.count += count;
            sum.pairs += 1;
        }
    }

    /// The clock read before an operation, when the frame times its operations.
    fn start(&self) -> Option<Instant> {
        self.timed.then(Instant::now)
    }

    /// The end of the frame: its time per operation kept, when it timed any.
    fn end(&mut self) {
        for kind in 0..KINDS {
            let sum = std::mem::take(&mut self.sums[kind]);
            if sum.count > 0 {
                let with = sum.nanoseconds as f64 / sum.count as f64;
                let less =
                    (sum.nanoseconds as f64 - sum.pairs as f64 * self.clock_ns) / sum.count as f64;
                self.with_clock[kind].push(with);
                self.less_clock[kind].push(less);
            }
        }
    }
}

/// What one participant gives back.
struct Done {
    tally: Tally,
    /// The blocks (C4) or tasks (C5) it took, warm-up included.
    taken: u64,
    /// Participant 0 only: the frame times, the allocations of each frame kept.
    frame_ns: Vec<f64>,
    allocated: Vec<f64>,
    posed: Value,
    class: &'static str,
    clock: Vec<f64>,
}

/// A range of blocks `[start, end)` as one item.
fn pack(start: u32, end: u32) -> u64 {
    (u64::from(start) << 32) | u64::from(end)
}

fn unpack(item: u64) -> (u32, u32) {
    // The two halves of a `u64`: nothing is dropped.
    ((item >> 32) as u32, item as u32)
}

/// A round of steals: every other participant tried once, from the next one on; `take` gets each
/// item stolen and says whether the round stops there. Whether every queue was empty in the round
/// (no item, no retry).
fn steal_round<F: Form>(
    me: usize,
    thieves: &[F::Thief],
    own: &F::Owner,
    tally: &mut Tally,
    take: &mut impl FnMut(u64) -> bool,
) -> bool {
    let p = thieves.len();
    let mut all_empty = true;
    for k in 1..p {
        let victim = &thieves[(me + k) % p];
        let start = tally.start();
        match F::steal(victim, own) {
            Got::Item(item) => {
                tally.record(STEAL_SUCCESS, 1, start);
                all_empty = false;
                if take(item) {
                    return false;
                }
            }
            Got::Empty => tally.record(STEAL_EMPTY, 1, start),
            Got::Retry => {
                tally.record(STEAL_RETRY, 1, start);
                all_empty = false;
            }
        }
    }
    all_empty
}

/// What C4 needs to work a block.
struct Block<'a> {
    input: &'a [f32],
    output: Vec<f32>,
    fmas: u32,
}

impl Block<'_> {
    fn work(&mut self) {
        pools::one_chunk(self.input, &mut self.output, self.fmas);
        black_box(&self.output);
    }
}

/// One frame of C4 for participant `me`: its range cut in two at each take, then steals, until
/// every block of the frame is done. The blocks it worked.
fn few_tasks<F: Form>(
    me: usize,
    blocks: u32,
    owner: &F::Owner,
    thieves: &[F::Thief],
    shared: &Shared,
    tally: &mut Tally,
    block: &mut Block<'_>,
) -> u64 {
    let p = thieves.len();
    let total = p as u64 * u64::from(blocks);
    // The part checked that the ranges of every participant hold in a `u32`; one that did not
    // would work nothing, and the series would say that not every block was taken.
    let mut current = u32::try_from(me)
        .ok()
        .and_then(|m| m.checked_mul(blocks))
        .and_then(|first| Some(pack(first, first.checked_add(blocks)?)));
    let (mut worked, mut unflushed) = (0_u64, 0_u64);
    loop {
        if let Some(range) = current {
            let (start, end) = unpack(range);
            if end - start > 1 {
                let middle = start + (end - start) / 2;
                let timed = tally.start();
                if F::push(owner, pack(middle, end)) {
                    tally.record(PUSH, 1, timed);
                    current = Some(pack(start, middle));
                } else {
                    // A full queue: the block is worked here, the rest kept.
                    tally.record(PUSH_REFUSED, 1, timed);
                    block.work();
                    worked += 1;
                    unflushed += 1;
                    current = Some(pack(start + 1, end));
                }
            } else {
                block.work();
                worked += 1;
                unflushed += 1;
                let timed = tally.start();
                current = F::pop(owner);
                if current.is_some() {
                    tally.record(POP, 1, timed);
                }
            }
            continue;
        }
        // Out of work of its own: what it did is counted, then it steals.
        if unflushed > 0 {
            shared.done.fetch_add(unflushed, Ordering::AcqRel);
            unflushed = 0;
        }
        if shared.done.load(Ordering::Acquire) >= total {
            return worked;
        }
        // The first item stolen ends the round.
        let mut stolen = None;
        steal_round::<F>(me, thieves, owner, tally, &mut |item| {
            stolen = Some(item);
            true
        });
        current = stolen;
    }
}

/// C5, an owner's part of a frame: it pushes `tasks` tasks (the run timed by one pair of reads),
/// counts itself among `pushers_done`, then takes back what is left (one pair of reads). The tasks
/// it took: those a full queue refused, taken at once, and those it popped.
fn push_and_take_back<F: Form>(
    tasks: u64,
    owner: &F::Owner,
    shared: &Shared,
    tally: &mut Tally,
) -> u64 {
    let (mut pushed, mut refused) = (0_u64, 0_u64);
    let start = tally.start();
    for task in 0..tasks {
        if F::push(owner, task) {
            pushed += 1;
        } else {
            // A full queue: the task is taken here.
            black_box(task);
            refused += 1;
        }
    }
    tally.record(PUSH, pushed, start);
    tally.record(PUSH_REFUSED, refused, None);
    shared.pushers_done.fetch_add(1, Ordering::AcqRel);
    let start = tally.start();
    let mut popped = 0_u64;
    while let Some(task) = F::pop(owner) {
        black_box(task);
        popped += 1;
    }
    tally.record(POP, popped, start);
    refused + popped
}

/// One frame of C5, one owner: participant 0 pushes `tasks` tasks, then takes back what is left;
/// the others steal from it until it has pushed them all and its queue is empty. The tasks taken.
fn one_owner<F: Form>(
    me: usize,
    tasks: u64,
    owner: &F::Owner,
    thieves: &[F::Thief],
    shared: &Shared,
    tally: &mut Tally,
) -> u64 {
    if me == 0 {
        return push_and_take_back::<F>(tasks, owner, shared, tally);
    }
    let mut taken = 0_u64;
    let victim = &thieves[0];
    loop {
        // Read before the steal: all pushed then, and empty now, is empty for good.
        let all_pushed = shared.pushers_done.load(Ordering::Acquire) == 1;
        let start = tally.start();
        match F::steal(victim, owner) {
            Got::Item(task) => {
                tally.record(STEAL_SUCCESS, 1, start);
                black_box(task);
                taken += 1;
            }
            Got::Empty => {
                tally.record(STEAL_EMPTY, 1, start);
                if all_pushed {
                    return taken;
                }
            }
            Got::Retry => tally.record(STEAL_RETRY, 1, start),
        }
    }
}

/// The share of `tasks` of participant `me` of `p`: the rest of the division to participant 0.
fn share(tasks: u64, me: usize, p: usize) -> u64 {
    tasks / p as u64 + if me == 0 { tasks % p as u64 } else { 0 }
}

/// One frame of C5, every participant an owner: it pushes its share and takes it back, then
/// steals from the others until all have pushed theirs and a round over the others finds every
/// queue empty. The tasks taken.
fn every_owner<F: Form>(
    me: usize,
    tasks: u64,
    owner: &F::Owner,
    thieves: &[F::Thief],
    shared: &Shared,
    tally: &mut Tally,
) -> u64 {
    let p = thieves.len();
    let mut taken = push_and_take_back::<F>(share(tasks, me, p), owner, shared, tally);
    loop {
        // Read before the round: every share pushed then, and every queue empty in the round, is
        // every queue empty for good (no item moves from a queue to another here).
        let all_pushed = shared.pushers_done.load(Ordering::Acquire) == p;
        // Every item stolen is taken, and the round goes on.
        let all_empty = steal_round::<F>(me, thieves, owner, tally, &mut |task| {
            black_box(task);
            taken += 1;
            false
        });
        if all_pushed && all_empty {
            return taken;
        }
    }
}

/// What the participants of a series share, besides their own queue.
struct Common<'a, F: Form> {
    thieves: &'a [F::Thief],
    shared: &'a Shared,
    ready: &'a Barrier,
    load: Load,
    shape: Shape,
    /// The input of a block of C4.
    input: &'a [f32],
}

/// One participant of a series: it poses its class, measures its clock, then works each frame
/// that participant 0 starts; participant 0 also drives the frames and times them.
fn participant<F: Form>(me: usize, owner: F::Owner, common: &Common<'_, F>) -> Done {
    let Common {
        thieves,
        shared,
        ready,
        load,
        shape,
        input,
    } = *common;
    let posed = platform::pose(Class::Interactive);
    let class = bench_runner::thread_class();
    let mut clock = clock_gaps();
    let clock_ns = clock_summary(&mut clock)[fields::KEPT_MEAN]
        .as_f64()
        .unwrap_or(0.0);
    let frames = usize::try_from(shape.frames).unwrap_or(0);
    let mut tally = Tally::new(frames.div_ceil(2), clock_ns);
    let mut block = Block {
        input,
        output: vec![0.0; shape.chunk_len],
        fmas: shape.fmas,
    };
    let (mut frame_ns, mut allocated) = if me == 0 {
        (Vec::with_capacity(frames), Vec::with_capacity(frames))
    } else {
        (Vec::new(), Vec::new())
    };
    let p = thieves.len();
    let mut taken = 0_u64;
    let mut frame = |tally: &mut Tally| -> u64 {
        tally.begin(shared);
        let took = match load {
            Load::FewTasks(blocks) => {
                few_tasks::<F>(me, blocks, &owner, thieves, shared, tally, &mut block)
            }
            Load::OneOwner(tasks) => one_owner::<F>(me, tasks, &owner, thieves, shared, tally),
            Load::EveryOwner(tasks) => every_owner::<F>(me, tasks, &owner, thieves, shared, tally),
        };
        tally.end();
        shared.finished.fetch_add(1, Ordering::AcqRel);
        took
    };
    F::prime(&thieves[me]);
    ready.wait();
    if me == 0 {
        for index in 0..shape.warmup + shape.frames {
            let kept = index >= shape.warmup;
            // The frames kept alternate: timed whole, then timing their operations.
            let timed = kept && (index - shape.warmup) % 2 == 1;
            shared.finished.store(0, Ordering::Relaxed);
            shared.done.store(0, Ordering::Relaxed);
            shared.pushers_done.store(0, Ordering::Relaxed);
            shared.kept.store(kept, Ordering::Relaxed);
            shared.timed.store(timed, Ordering::Relaxed);
            let before = allocations();
            let start = Instant::now();
            shared.generation.store(index + 1, Ordering::Release);
            taken += frame(&mut tally);
            while shared.finished.load(Ordering::Acquire) < p {
                spin_loop();
            }
            let took = start.elapsed();
            let after = allocations();
            if kept {
                allocated.push((after - before) as f64);
                if !timed {
                    frame_ns.push(to_u64(took.as_nanos()) as f64);
                }
            }
        }
        shared.stop.store(true, Ordering::Release);
    } else {
        let mut seen = 0;
        loop {
            let now = shared.generation.load(Ordering::Acquire);
            if now != seen {
                seen = now;
                taken += frame(&mut tally);
                continue;
            }
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
            spin_loop();
        }
    }
    Done {
        tally,
        taken,
        frame_ns,
        allocated,
        posed,
        class,
        clock,
    }
}

/// The capacity of the queue of participant `me` for `load` (a form that grows reads nothing of
/// it): the blocks of a range in C4, which bound its entries; in C5, the tasks it pushes, and one
/// for a queue that is only a thief's own.
fn capacity(load: Load, me: usize, p: usize) -> usize {
    let items = match load {
        Load::FewTasks(blocks) => u64::from(blocks),
        Load::OneOwner(tasks) => {
            if me == 0 {
                tasks
            } else {
                1
            }
        }
        Load::EveryOwner(tasks) => share(tasks, me, p),
    };
    usize::try_from(items).unwrap_or(usize::MAX)
}

/// One series of `F`.
fn series<F: Form>(load: Load, p: usize, shape: Shape, input: &[f32]) -> Value {
    let owners: Vec<F::Owner> = (0..p).map(|me| F::owner(capacity(load, me, p))).collect();
    let thieves: Vec<F::Thief> = owners.iter().map(F::thief).collect();
    let shared = Shared::default();
    let ready = Barrier::new(p);
    let common = Common::<F> {
        thieves: &thieves,
        shared: &shared,
        ready: &ready,
        load,
        shape,
        input,
    };
    let started = Instant::now();
    let mut finished: Vec<Option<Done>> = std::thread::scope(|scope| {
        let common = &common;
        let handles: Vec<_> = owners
            .into_iter()
            .enumerate()
            .map(|(me, owner)| scope.spawn(move || participant::<F>(me, owner, common)))
            .collect();
        handles.into_iter().map(|h| h.join().ok()).collect()
    });
    let seconds = started.elapsed().as_secs_f64();
    // A participant lost gave no pose back: `null`, a failure (in the probe's release build, which
    // aborts on a panic, the whole process stops before: a test build can see one).
    let poses: Vec<Value> = finished
        .iter_mut()
        .map(|d| d.as_mut().map_or(Value::Null, |d| d.posed.take()))
        .collect();
    let mut done: Vec<Done> = finished.into_iter().flatten().collect();
    let frames_total = shape.warmup + shape.frames;
    let expected = match load {
        Load::FewTasks(blocks) => p as u64 * u64::from(blocks) * frames_total,
        Load::OneOwner(tasks) | Load::EveryOwner(tasks) => tasks * frames_total,
    };
    let taken: u64 = done.iter().map(|d| d.taken).sum();
    let mut clock: Vec<f64> = done.iter().flat_map(|d| d.clock.iter().copied()).collect();
    let (mut frame_ns, mut allocated) = done
        .first_mut()
        .map(|d| {
            (
                std::mem::take(&mut d.frame_ns),
                std::mem::take(&mut d.allocated),
            )
        })
        .unwrap_or_default();
    let frames_allocating = allocated.iter().filter(|a| **a > 0.0).count();
    let attempts = |kind: usize| -> u64 { done.iter().map(|d| d.tally.attempts[kind]).sum() };
    let operations: serde_json::Map<String, Value> = (0..KINDS)
        .map(|kind| {
            let mut with: Vec<f64> = done
                .iter()
                .flat_map(|d| d.tally.with_clock[kind].iter().copied())
                .collect();
            let mut less: Vec<f64> = done
                .iter()
                .flat_map(|d| d.tally.less_clock[kind].iter().copied())
                .collect();
            (
                KIND_NAMES[kind].to_owned(),
                json!({
                    "count_in_the_frames_timing_their_operations": attempts(kind),
                    "per_frame_mean_ns": summary(&mut with),
                    fields::PER_FRAME_MEAN_LESS_THE_CLOCK: summary(&mut less),
                }),
            )
        })
        .collect();
    let steals = attempts(STEAL_SUCCESS) + attempts(STEAL_EMPTY) + attempts(STEAL_RETRY);
    let mut described = json!({
        fields::PARTICIPANTS: p,
        fields::SECONDS: seconds,
        fields::POSE_FAILURES: platform::pose_failures(&poses),
        "classes_read": done.iter().map(|d| d.class).collect::<Vec<_>>(),
        fields::FRAME_NS: summary(&mut frame_ns),
        fields::ALLOCATIONS_STEADY: {
            fields::FRAMES_WITH_ALLOCATIONS: frames_allocating,
            fields::PER_FRAME: summary(&mut allocated),
        },
        fields::OPERATIONS: operations,
        fields::EMPTY_STEAL_SHARE: (steals > 0).then(|| attempts(STEAL_EMPTY) as f64 / steals as f64),
        "clock_overhead_ns": clock_summary(&mut clock),
        fields::EVERY_ITEM_TAKEN_ONCE: taken == expected && done.len() == p,
    });
    match load {
        Load::FewTasks(blocks) => {
            described[fields::LOAD] = json!(fields::C4);
            described[fields::BLOCKS_PER_PARTICIPANT] = json!(blocks);
        }
        Load::OneOwner(tasks) | Load::EveryOwner(tasks) => {
            described[fields::LOAD] = json!(fields::C5);
            described[fields::WAY] = json!(load.way());
            described[fields::TASKS_PER_FRAME] = json!(tasks);
        }
    }
    described
}

/// One series, by the name of its form.
fn run_series(one: Series, shape: Shape, input: &[f32]) -> Result<Value, String> {
    let mut result = match one.form {
        ChaseLev::NAME => series::<ChaseLev>(one.load, one.participants, shape, input),
        FixedCapacity::NAME => series::<FixedCapacity>(one.load, one.participants, shape, input),
        other => return Err(bench_runner::unknown(fields::QUEUE, other)),
    };
    result[fields::QUEUE] = json!(one.form);
    Ok(result)
}

pub fn run(args: &Args) -> Result<Value, String> {
    let load = args.text(fields::LOAD)?;
    let queues: Vec<String> = args.values(fields::QUEUES)?;
    let machine = Machine::read();
    let asked: Vec<String> = args.values(fields::PARTICIPANTS)?;
    let participants = machine.counts(&asked)?;
    let shape = Shape {
        frames: args.value(fields::FRAMES)?,
        warmup: args.value(fields::WARMUP_FRAMES)?,
        chunk_len: args.value(fields::CHUNK_LEN)?,
        fmas: args.value(fields::FMAS)?,
    };
    let seed: u64 = args.value(fields::SEED)?;
    if shape.frames == 0 || shape.chunk_len == 0 {
        return Err("frames and chunk-len must be positive".into());
    }
    for q in &queues {
        if !FORMS.contains(&q.as_str()) {
            return Err(bench_runner::unknown_among(
                fields::QUEUE,
                q,
                &FORMS.join(", "),
            ));
        }
    }
    let loads: Vec<Load> = match load {
        fields::C4 => {
            let blocks: Vec<u32> = args.values(fields::BLOCKS)?;
            let most_participants = participants.iter().max().copied().unwrap_or(1);
            for &b in &blocks {
                // Every range of every participant, its end included, holds in a `u32`.
                let fits = u64::from(b)
                    .checked_mul(most_participants as u64)
                    .is_some_and(|end| end <= u64::from(u32::MAX));
                if b == 0 || !fits {
                    return Err(format!(
                        "blocks {b}: at least 1, and the blocks of {most_participants} participants within {}",
                        u32::MAX
                    ));
                }
            }
            blocks.into_iter().map(Load::FewTasks).collect()
        }
        fields::C5 => {
            let tasks: u64 = args.value(fields::TASKS)?;
            if tasks == 0 || tasks > MOST_TASKS {
                return Err(format!("tasks: from 1 to {MOST_TASKS}"));
            }
            vec![Load::OneOwner(tasks), Load::EveryOwner(tasks)]
        }
        other => {
            return Err(bench_runner::unknown_among(fields::LOAD, other, "C4, C5"));
        }
    };
    // The input of a block: the first chunk of D's input.
    let input = pools::input_chunk(shape.chunk_len);
    let mut series: Vec<Series> = Vec::new();
    for form in FORMS.into_iter().filter(|f| queues.iter().any(|q| q == f)) {
        for &load in &loads {
            for &p in &participants {
                series.push(Series {
                    form,
                    load,
                    participants: p,
                });
            }
        }
    }
    SplitMix64::new(seed).shuffle(&mut series);
    let mut ran = Vec::with_capacity(series.len());
    let mut results = Vec::with_capacity(series.len());
    for one in series {
        ran.push(one.name());
        results.push(run_series(one, shape, &input)?);
    }
    Ok(json!({
        fields::LOAD: load,
        fields::QUEUES: queues,
        "participants_resolved": machine.described(&asked, &participants),
        fields::FRAMES: shape.frames,
        "warmup_frames": shape.warmup,
        "frames_timed_whole": shape.frames.div_ceil(2),
        "frames_timing_their_operations": shape.frames / 2,
        "elements_per_block": shape.chunk_len,
        crate::stats::MULTIPLY_ADDS_PER_ELEMENT: shape.fmas,
        fields::ORDER_SEED: seed,
        fields::ORDER: ran,
        "timing": format!("the frames kept alternate: the first timed whole by participant 0 (frame_ns), the next timing its operations (C4: each push, pop and steal alone; C5: the run of the pushes and the run of the pops of each participant by one pair of reads, each steal alone; a thief's run ends with the round that found every queue empty, which it counts); per operation, for each participant and each frame that timed it, the sum of its timings divided by its count (per_frame_mean_ns), and the same less the mean cost of the pairs of reads it carries ({}, the mean measured in each thread before the start, interruptions left out); the counts (count_in_the_frames_timing_their_operations, empty_steal_share) those of the frames that time their operations only, the frames timed whole counting nothing", fields::PER_FRAME_MEAN_LESS_THE_CLOCK),
        fields::SERIES: results,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape() -> Shape {
        Shape {
            frames: 6,
            warmup: 2,
            chunk_len: 16,
            fmas: 4,
        }
    }

    #[test]
    fn a_range_is_one_item_and_back() {
        assert_eq!(unpack(pack(3, 1 << 20)), (3, 1 << 20));
        assert_eq!(
            unpack(pack(u32::MAX - 1, u32::MAX)),
            (u32::MAX - 1, u32::MAX)
        );
    }

    #[test]
    fn shares_make_every_task() {
        let total: u64 = (0..5).map(|me| share(103, me, 5)).sum();
        assert_eq!(total, 103);
        assert_eq!(share(103, 0, 5), 23);
        assert_eq!(share(103, 4, 5), 20);
    }

    #[test]
    fn every_series_takes_every_item_once() {
        let input = pools::input_chunk(16);
        for form in FORMS {
            for load in [
                Load::FewTasks(64),
                Load::OneOwner(5_000),
                Load::EveryOwner(5_000),
            ] {
                for p in [1, 3] {
                    let one = Series {
                        form,
                        load,
                        participants: p,
                    };
                    let result = run_series(one, shape(), &input);
                    assert!(
                        result.as_ref().is_ok_and(
                            |r| r["every_item_taken_once"] == true && r["pose_failures"] == 0
                        ),
                        "{}: {result:?}",
                        one.name()
                    );
                    let result = result.unwrap_or_default();
                    // Half the frames kept timed whole, half timing their operations.
                    assert_eq!(result["frame_ns"]["count"], 3, "{}", one.name());
                    assert_eq!(result["allocations_steady"]["per_frame"]["count"], 6);
                    let pushes = &result["operations"]["push"];
                    assert!(
                        pushes["per_frame_mean_ns"]["count"]
                            .as_u64()
                            .is_some_and(|n| (1..=3 * p as u64).contains(&n)),
                        "{}: {pushes}",
                        one.name()
                    );
                }
            }
        }
    }

    /// The allocations are those of the whole process, and the tests run side by side: that a
    /// form allocates in its frames is read here, that one never does only in a run of the part
    /// alone (README.md, « Essai à blanc »).
    #[test]
    fn a_queue_that_grows_allocates_in_its_frames() {
        // crossbeam-deque grows past 64 items: one owner pushing 5 000 allocates.
        let input = pools::input_chunk(16);
        let one = Series {
            form: ChaseLev::NAME,
            load: Load::OneOwner(5_000),
            participants: 1,
        };
        let result = run_series(one, shape(), &input).unwrap_or_default();
        assert!(
            result["allocations_steady"]["frames_with_allocations"]
                .as_u64()
                .is_some_and(|n| n > 0)
        );
    }

    #[test]
    fn the_part_runs_its_series_in_the_order_drawn() {
        let mut pairs = vec![
            ("load", "C4"),
            ("queues", "crossbeam-deque,st3"),
            ("participants", "1,2"),
            ("frames", "4"),
            ("warmup-frames", "1"),
            ("chunk-len", "16"),
            ("fmas", "4"),
            ("seed", "7"),
            ("blocks", "8,64"),
        ];
        let line = |pairs: &[(&str, &str)]| -> Vec<String> {
            let mut all = vec!["stealing".to_owned()];
            for (k, v) in pairs {
                all.push(format!("--{k}"));
                all.push((*v).to_owned());
            }
            all
        };
        let parsed = Args::parse(line(&pairs));
        assert!(parsed.is_ok());
        let Ok(args) = parsed else {
            return;
        };
        let result = run(&args);
        assert!(result.is_ok(), "{result:?}");
        assert!(args.finish().is_ok());
        let result = result.unwrap_or_default();
        assert_eq!(result["order"].as_array().map(Vec::len), Some(8));
        assert_eq!(result["participants_resolved"]["counts"], json!([1, 2]));
        // A load unknown, a queue unknown: refused.
        pairs[0] = ("load", "C6");
        let parsed = Args::parse(line(&pairs));
        assert!(parsed.is_ok_and(|a| run(&a).is_err()));
    }
}
