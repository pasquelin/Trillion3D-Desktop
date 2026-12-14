//! Part D: task libraries, their speed and their allocations, against one thread alone. The
//! first pass of the demand measures two (`rayon-core`, `chili`); its second pass adds two more
//! (`forte`, `bevy_tasks`), run by the same harness (part D2nd of the bench's command).
//!
//! The data are plain arrays of `f32` cut in chunks; no ECS. Every candidate runs the same
//! loads, split the same way (a binary tree of `join` down to a leaf of chunks; `bevy_tasks`,
//! which has no `join`, spawns one task per leaf in a scope):
//! - D1 "wide loop": every element through a chain of multiply-adds;
//! - D2 "frame graph": D1, then two independent passes that read its result;
//! - D3 "small tasks": empty tasks in chains (each task of a chain depends on the one before);
//! - D4 "rest between frames": D2 with a pause between frames, the workers falling asleep;
//!   also the time from the start of a frame until the asked number of threads work.
//!
//! Fairness: each candidate runs with the same number of computing threads, every one of them
//! made from (or being) a fresh driver thread posed interactive, inheriting its class or not
//! the same way (the class of each is read back and published). With `rayon-core`, the frame
//! loop runs inside one `install`, on a worker of the pool (its threads are made by the bench,
//! through `spawn_handler`); with `chili`, on the driver, which is one of the pool's threads
//! (`chili` counts the calling thread in its thread count, and makes one more thread of its
//! own for its heartbeat); with `forte`, on the driver, a member of the pool beside the pool's
//! own workers (one fewer than the count); with `bevy_tasks`, on the driver, which runs tasks of
//! the pool while it waits for its scope, beside the pool's own threads (one fewer than the
//! count). The candidates and their thread counts run in an order drawn from the seed the
//! bench's command gives.
//!
//! The thread counts are said by what the machine has (`participants.rs`, DEC-148): a number,
//! `fast` or `all`.

use crate::candidates::CANDIDATES;
use crate::fields;
use crate::participants::Machine;
use crate::platform::{self, Class};
use crate::stats::{allocations, now_ns, summary, to_u64};
use bench_runner::SplitMix64;
use bench_runner::arguments::Args;
use serde_json::{Value, json};
use std::cell::Cell;
use std::hint::black_box;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// A load of the part, read once from its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Load {
    D1,
    D2,
    D3,
    D4,
}

/// The loads.
const LOADS: [Load; 4] = [Load::D1, Load::D2, Load::D3, Load::D4];

impl Load {
    fn named(name: &str) -> Result<Load, String> {
        LOADS
            .into_iter()
            .find(|l| l.name() == name)
            .ok_or_else(|| bench_runner::unknown(fields::LOAD, name))
    }

    fn name(self) -> &'static str {
        match self {
            Load::D1 => fields::D1,
            Load::D2 => fields::D2,
            Load::D3 => fields::D3,
            Load::D4 => fields::D4,
        }
    }
}

/// The candidates that run D3 only.
const D3_ONLY: [&str; 2] = [fields::RAYON_CORE_SCOPE, fields::FORTE_SCOPE];

/// The candidates whose pool is left without work, untimed, `settle` after it starts (see
/// `Shape::settle`): those whose threads sleep on a lock and a condition made on their first use
/// (`rayon-core`; `bevy_tasks`, whose threads wait in `futures-lite`'s `block_on`), and `forte`,
/// for the same footing.
const SETTLED: [&str; 5] = [
    fields::RAYON_CORE,
    fields::RAYON_CORE_SCOPE,
    fields::FORTE,
    fields::FORTE_SCOPE,
    fields::BEVY_TASKS,
];

/// The pool of `forte`: a static, as `forte` makes its pools (`ThreadPool::new` is `const`, and
/// every method takes `&'static self`), resized for each run and emptied after it. One run at a
/// time uses it.
static FORTE: forte::ThreadPool = forte::ThreadPool::new();

/// The most members a pool of `forte` 1.0.0-beta.2 holds, its workers and the threads that join
/// it together (its documentation: « at most 32 participating threads »): a limit of the library,
/// not a setting. A run of more threads is not made, and the result says so.
const FORTE_MOST_MEMBERS: usize = 32;

/// The most threads whose class is read back in one pool: the length of a static table, so a
/// constant, far above the threads of the machine (12) and of the default pools of D; the
/// threads past it are not read back.
const SLOTS: usize = 256;

/// The shape of the loads.
#[derive(Clone, Copy)]
struct Shape {
    chunk_len: usize,
    chunks: usize,
    fmas: u32,
    leaf_chunks: usize,
    chains: usize,
    chain_len: usize,
    pause: Duration,
    frames: usize,
    warmup: usize,
    /// The posing passes at most, outside the measure, until every thread of a pool without a
    /// hook on its threads (`chili`) has posed the class.
    pose_passes: usize,
    /// The untimed wait, once a pool of [`SETTLED`] runs, in which each of its threads, out of
    /// work, goes to sleep a first time.
    settle: Duration,
}

/// What the leaves record, when asked: the threads that work in a frame (D4), the class of
/// each thread (once per pool). Atomics and thread-local cells, no allocation.
static FRAME: AtomicU64 = AtomicU64::new(0);
static ARRIVED: AtomicUsize = AtomicUsize::new(0);
static TARGET: AtomicUsize = AtomicUsize::new(0);
static RAMP_END_NS: AtomicU64 = AtomicU64::new(0);
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static CLASS_OF_SLOT: [AtomicI64; SLOTS] = [const { AtomicI64::new(i64::MIN) }; SLOTS];

/// The threads of the pool that posed the interactive class in a posing pass, and those whose
/// pose failed (an error or a degraded grant of `gdt-cpus`).
static POSED_THREADS: AtomicUsize = AtomicUsize::new(0);
static POOL_POSE_FAILURES: AtomicUsize = AtomicUsize::new(0);
/// The class of chili's heartbeat thread, which the bench can neither pose nor read back: it
/// runs no leaf, and chili 0.2.1 gives no hook on it (it is made by `thread::spawn`, in the
/// default class).
const CHILI_HEARTBEAT_CLASS: &str = "default, not posed";
/// Each thread of a candidate's pool by an index of its own, kept across the passes (a slot of
/// `CLASS_OF_SLOT` lasts one pass): whether it was ever read back in another class than
/// interactive, and whether it posed the class in a posing pass. They let the threads out of
/// the class be counted once each, whichever passes saw them.
static CANDIDATE: AtomicU64 = AtomicU64::new(0);
static NEXT_THREAD: AtomicUsize = AtomicUsize::new(0);
static IN_ANOTHER_CLASS: [AtomicBool; SLOTS] = [const { AtomicBool::new(false) }; SLOTS];
static POSED_BY_A_PASS: [AtomicBool; SLOTS] = [const { AtomicBool::new(false) }; SLOTS];

thread_local! {
    static SEEN_FRAME: Cell<u64> = const { Cell::new(0) };
    static SLOT: Cell<(u64, usize)> = const { Cell::new((0, usize::MAX)) };
    /// The generation in which this thread posed the class, in a posing pass.
    static POSED_IN: Cell<u64> = const { Cell::new(0) };
    /// This thread's index in the candidate's pool, and the candidate it was given in.
    static THREAD: Cell<(u64, usize)> = const { Cell::new((0, usize::MAX)) };
}

/// The calling thread's index in the current candidate's pool, given at its first leaf.
fn thread_index() -> usize {
    let candidate = CANDIDATE.load(Ordering::Relaxed);
    let (given_in, mut index) = THREAD.get();
    if given_in != candidate {
        index = NEXT_THREAD.fetch_add(1, Ordering::Relaxed);
        THREAD.set((candidate, index));
    }
    index
}

/// A new candidate: no thread has an index, none is marked.
fn begin_candidate() {
    CANDIDATE.fetch_add(1, Ordering::Relaxed);
    NEXT_THREAD.store(0, Ordering::Relaxed);
    for (other, posed) in IN_ANOTHER_CLASS.iter().zip(&POSED_BY_A_PASS) {
        other.store(false, Ordering::Relaxed);
        posed.store(false, Ordering::Relaxed);
    }
    POSED_THREADS.store(0, Ordering::Relaxed);
    POOL_POSE_FAILURES.store(0, Ordering::Relaxed);
}

/// The threads of the candidate's pool out of the class, each once: those read back in another
/// class by any pass, and those of `not_posed` (no posing pass reached them) that no pass read
/// back in another class; at most `threads`.
fn threads_out_of_the_class(not_posed: usize, threads: usize) -> usize {
    let seen = NEXT_THREAD.load(Ordering::Relaxed).min(SLOTS);
    let marks = IN_ANOTHER_CLASS[..seen]
        .iter()
        .zip(&POSED_BY_A_PASS[..seen])
        .map(|(o, p)| (o.load(Ordering::Relaxed), p.load(Ordering::Relaxed)));
    count_out_of_the_class(marks, not_posed, threads)
}

/// [`threads_out_of_the_class`] from the marks of each thread seen (read in another class,
/// posed by a pass): those read in another class, and those of `not_posed` not among them (a
/// thread read in another class that no pass posed is one of `not_posed` already); at most
/// `threads`.
fn count_out_of_the_class(
    marks: impl Iterator<Item = (bool, bool)>,
    not_posed: usize,
    threads: usize,
) -> usize {
    let (mut other, mut other_not_posed) = (0, 0);
    for (in_another_class, posed) in marks {
        if in_another_class {
            other += 1;
            other_not_posed += usize::from(!posed);
        }
    }
    (other + not_posed.saturating_sub(other_not_posed)).min(threads)
}

/// What a leaf does besides its work.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Watch {
    Nothing,
    /// Count the threads that work in this frame (D4).
    Arrivals,
    /// Read the class of the thread (once per pool, outside the measure).
    Classes,
    /// Pose the interactive class on the thread, once per pool, outside the measure: the way to
    /// put the threads of a pool that has no hook on its own threads (`chili`) in the class.
    Pose,
}

/// Poses the interactive class on the calling thread of the pool, counted, a failure apart.
fn pose_pool_thread() {
    if platform::pose_failed(&platform::pose(Class::Interactive)) {
        POOL_POSE_FAILURES.fetch_add(1, Ordering::Relaxed);
    }
}

fn note(watch: Watch) {
    match watch {
        Watch::Nothing => {}
        Watch::Arrivals => {
            let frame = FRAME.load(Ordering::Relaxed);
            if SEEN_FRAME.get() != frame {
                SEEN_FRAME.set(frame);
                let arrived = ARRIVED.fetch_add(1, Ordering::AcqRel) + 1;
                if arrived == TARGET.load(Ordering::Relaxed) {
                    RAMP_END_NS.store(now_ns(), Ordering::Release);
                }
            }
        }
        Watch::Classes => {
            let generation = GENERATION.load(Ordering::Relaxed);
            let (seen, mut slot) = SLOT.get();
            if seen != generation {
                slot = NEXT_SLOT.fetch_add(1, Ordering::Relaxed);
                SLOT.set((generation, slot));
            }
            // Every thread a readback sees takes its index for the candidate, whatever its class,
            // so that the threads seen over all the passes are counted.
            let index = thread_index();
            let raw = bench_runner::thread_class_raw();
            if let Some(cell) = CLASS_OF_SLOT.get(slot) {
                cell.store(raw as i64, Ordering::Relaxed);
            }
            if bench_runner::class_name(raw) != Class::Interactive.name()
                && let Some(other) = IN_ANOTHER_CLASS.get(index)
            {
                other.store(true, Ordering::Relaxed);
            }
        }
        Watch::Pose => {
            let generation = GENERATION.load(Ordering::Relaxed);
            if POSED_IN.get() != generation {
                POSED_IN.set(generation);
                pose_pool_thread();
                POSED_THREADS.fetch_add(1, Ordering::Relaxed);
                if let Some(posed) = POSED_BY_A_PASS.get(thread_index()) {
                    posed.store(true, Ordering::Relaxed);
                }
            }
        }
    }
}

/// The leaf: every element through `fmas` dependent multiply-adds.
fn kernel(src: &[f32], dst: &mut [f32], fmas: u32, (m, k): (f32, f32), watch: Watch) {
    note(watch);
    for (s, d) in src.iter().zip(dst.iter_mut()) {
        let mut v = *s;
        for _ in 0..fmas {
            v = v.mul_add(m, k);
        }
        *d = v;
    }
}

/// Where a slice of whole chunks is cut in two halves of whole chunks.
fn middle(len: usize, shape: &Shape) -> usize {
    (len / shape.chunk_len / 2) * shape.chunk_len
}

fn is_leaf(len: usize, shape: &Shape) -> bool {
    len / shape.chunk_len <= shape.leaf_chunks
}

/// The three pairs of constants of the passes of D1 and D2.
const PASS_1: (f32, f32) = (0.999_9, 0.000_1);
const PASS_2: (f32, f32) = (1.000_1, -0.000_1);
const PASS_3: (f32, f32) = (0.5, 0.25);

/// The input of D, the same for every candidate: element `i` is `(i % INPUT_PERIOD) ×
/// INPUT_STEP`, a ramp from 0 to 0.999 repeated: it defines the load, like the constants of
/// the passes.
const INPUT_PERIOD: usize = 1000;
const INPUT_STEP: f32 = 0.001;

/// The work of one chunk of D1, `fmas` multiply-adds per element of `src` into `dst`: a block of
/// part C4 (`stealing.rs`) costs it.
pub fn one_chunk(src: &[f32], dst: &mut [f32], fmas: u32) {
    kernel(src, dst, fmas, PASS_1, Watch::Nothing);
}

/// The first `len` elements of D's input: the input of a block of part C4.
pub fn input_chunk(len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| (i % INPUT_PERIOD) as f32 * INPUT_STEP)
        .collect()
}

/// The arrays a frame reads and writes.
struct Data {
    input: Vec<f32>,
    first: Vec<f32>,
    second: Vec<f32>,
    third: Vec<f32>,
}

impl Data {
    fn new(shape: &Shape) -> Data {
        let len = shape.chunk_len * shape.chunks;
        Data {
            input: input_chunk(len),
            first: vec![0.0; len],
            second: vec![0.0; len],
            third: vec![0.0; len],
        }
    }
}

// ---- sequential ----

fn seq_frame(load: Load, data: &mut Data, shape: &Shape) {
    match load {
        Load::D1 => kernel(
            &data.input,
            &mut data.first,
            shape.fmas,
            PASS_1,
            Watch::Nothing,
        ),
        Load::D3 => {
            for _ in 0..shape.chains * shape.chain_len {
                black_box(());
            }
        }
        Load::D2 | Load::D4 => {
            seq_frame(Load::D1, data, shape);
            kernel(
                &data.first,
                &mut data.second,
                shape.fmas,
                PASS_2,
                Watch::Nothing,
            );
            kernel(
                &data.first,
                &mut data.third,
                shape.fmas,
                PASS_3,
                Watch::Nothing,
            );
        }
    }
}

// ---- rayon-core ----

fn rayon_map(src: &[f32], dst: &mut [f32], shape: &Shape, pass: (f32, f32), watch: Watch) {
    if is_leaf(src.len(), shape) {
        kernel(src, dst, shape.fmas, pass, watch);
        return;
    }
    let mid = middle(src.len(), shape);
    let (s1, s2) = src.split_at(mid);
    let (d1, d2) = dst.split_at_mut(mid);
    rayon_core::join(
        || rayon_map(s1, d1, shape, pass, watch),
        || rayon_map(s2, d2, shape, pass, watch),
    );
}

fn rayon_chain(left: usize) {
    if left == 0 {
        return;
    }
    rayon_core::join(|| black_box(()), || rayon_chain(left - 1));
}

fn rayon_chains(chains: usize, len: usize) {
    if chains == 1 {
        rayon_chain(len);
        return;
    }
    let half = chains / 2;
    rayon_core::join(
        || rayon_chains(half, len),
        || rayon_chains(chains - half, len),
    );
}

fn rayon_link<'s>(scope: &rayon_core::Scope<'s>, left: usize) {
    black_box(());
    if left > 1 {
        scope.spawn(move |s| rayon_link(s, left - 1));
    }
}

fn rayon_frame(load: Load, data: &mut Data, shape: &Shape, watch: Watch, scoped: bool) {
    match load {
        Load::D1 => rayon_map(&data.input, &mut data.first, shape, PASS_1, watch),
        Load::D3 if scoped => rayon_core::scope(|s| {
            for _ in 0..shape.chains {
                s.spawn(|s| rayon_link(s, shape.chain_len));
            }
        }),
        Load::D3 => rayon_chains(shape.chains, shape.chain_len),
        Load::D2 | Load::D4 => {
            rayon_frame(Load::D1, data, shape, watch, scoped);
            let (first, second, third) = (&data.first, &mut data.second, &mut data.third);
            rayon_core::join(
                || rayon_map(first, second, shape, PASS_2, watch),
                || rayon_map(first, third, shape, PASS_3, watch),
            );
        }
    }
}

// ---- chili ----

fn chili_map(
    scope: &mut chili::Scope<'_>,
    src: &[f32],
    dst: &mut [f32],
    shape: &Shape,
    pass: (f32, f32),
    watch: Watch,
) {
    if is_leaf(src.len(), shape) {
        kernel(src, dst, shape.fmas, pass, watch);
        return;
    }
    let mid = middle(src.len(), shape);
    let (s1, s2) = src.split_at(mid);
    let (d1, d2) = dst.split_at_mut(mid);
    scope.join(
        |s| chili_map(s, s1, d1, shape, pass, watch),
        |s| chili_map(s, s2, d2, shape, pass, watch),
    );
}

fn chili_chain(scope: &mut chili::Scope<'_>, left: usize) {
    if left == 0 {
        return;
    }
    scope.join(|_| black_box(()), |s| chili_chain(s, left - 1));
}

fn chili_chains(scope: &mut chili::Scope<'_>, chains: usize, len: usize) {
    if chains == 1 {
        chili_chain(scope, len);
        return;
    }
    let half = chains / 2;
    scope.join(
        |s| chili_chains(s, half, len),
        |s| chili_chains(s, chains - half, len),
    );
}

fn chili_frame(
    scope: &mut chili::Scope<'_>,
    load: Load,
    data: &mut Data,
    shape: &Shape,
    watch: Watch,
) {
    match load {
        Load::D1 => chili_map(scope, &data.input, &mut data.first, shape, PASS_1, watch),
        Load::D3 => chili_chains(scope, shape.chains, shape.chain_len),
        Load::D2 | Load::D4 => {
            chili_frame(scope, Load::D1, data, shape, watch);
            let (first, second, third) = (&data.first, &mut data.second, &mut data.third);
            scope.join(
                |s| chili_map(s, first, second, shape, PASS_2, watch),
                |s| chili_map(s, first, third, shape, PASS_3, watch),
            );
        }
    }
}

// ---- forte ----

fn forte_map(
    worker: &forte::Worker,
    src: &[f32],
    dst: &mut [f32],
    shape: &Shape,
    pass: (f32, f32),
    watch: Watch,
) {
    if is_leaf(src.len(), shape) {
        kernel(src, dst, shape.fmas, pass, watch);
        return;
    }
    let mid = middle(src.len(), shape);
    let (s1, s2) = src.split_at(mid);
    let (d1, d2) = dst.split_at_mut(mid);
    worker.join(
        |w| forte_map(w, s1, d1, shape, pass, watch),
        |w| forte_map(w, s2, d2, shape, pass, watch),
    );
}

fn forte_chain(worker: &forte::Worker, left: usize) {
    if left == 0 {
        return;
    }
    worker.join(|_| black_box(()), |w| forte_chain(w, left - 1));
}

fn forte_chains(worker: &forte::Worker, chains: usize, len: usize) {
    if chains == 1 {
        forte_chain(worker, len);
        return;
    }
    let half = chains / 2;
    worker.join(
        |w| forte_chains(w, half, len),
        |w| forte_chains(w, chains - half, len),
    );
}

fn forte_link<'scope>(scope: &'scope forte::Scope<'scope, '_>, left: usize) {
    black_box(());
    if left > 1 {
        scope.spawn(move |_: &forte::Worker| forte_link(scope, left - 1));
    }
}

fn forte_frame(
    worker: &forte::Worker,
    load: Load,
    data: &mut Data,
    shape: &Shape,
    watch: Watch,
    scoped: bool,
) {
    match load {
        Load::D1 => forte_map(worker, &data.input, &mut data.first, shape, PASS_1, watch),
        Load::D3 if scoped => {
            let len = shape.chain_len;
            worker.scope(|s| {
                for _ in 0..shape.chains {
                    s.spawn(move |_: &forte::Worker| forte_link(s, len));
                }
            });
        }
        Load::D3 => forte_chains(worker, shape.chains, shape.chain_len),
        Load::D2 | Load::D4 => {
            forte_frame(worker, Load::D1, data, shape, watch, scoped);
            let (first, second, third) = (&data.first, &mut data.second, &mut data.third);
            worker.join(
                |w| forte_map(w, first, second, shape, PASS_2, watch),
                |w| forte_map(w, first, third, shape, PASS_3, watch),
            );
        }
    }
}

// ---- bevy_tasks ----

/// One task per leaf of `leaf_chunks` chunks, spawned in `scope`: the same leaves as the tree of
/// the other candidates when the chunks are a power of two (the default).
fn bevy_leaves<'scope, 'env>(
    scope: &'scope bevy_tasks::Scope<'scope, 'env, ()>,
    src: &'env [f32],
    dst: &'env mut [f32],
    shape: &'env Shape,
    pass: (f32, f32),
    watch: Watch,
) {
    let leaf = shape.chunk_len * shape.leaf_chunks;
    for (s, d) in src.chunks(leaf).zip(dst.chunks_mut(leaf)) {
        scope.spawn(async move { kernel(s, d, shape.fmas, pass, watch) });
    }
}

fn bevy_link<'scope>(scope: &'scope bevy_tasks::Scope<'scope, '_, ()>, left: usize) {
    black_box(());
    if left > 1 {
        scope.spawn(async move { bevy_link(scope, left - 1) });
    }
}

fn bevy_frame(
    pool: &bevy_tasks::TaskPool,
    load: Load,
    data: &mut Data,
    shape: &Shape,
    watch: Watch,
) {
    match load {
        Load::D1 => {
            let (input, first) = (&data.input, &mut data.first);
            pool.scope(|s| bevy_leaves(s, input, first, shape, PASS_1, watch));
        }
        Load::D3 => {
            let len = shape.chain_len;
            pool.scope(|s| {
                for _ in 0..shape.chains {
                    s.spawn(async move { bevy_link(s, len) });
                }
            });
        }
        Load::D2 | Load::D4 => {
            bevy_frame(pool, Load::D1, data, shape, watch);
            let (first, second, third) = (&data.first, &mut data.second, &mut data.third);
            pool.scope(|s| {
                bevy_leaves(s, first, second, shape, PASS_2, watch);
                bevy_leaves(s, first, third, shape, PASS_3, watch);
            });
        }
    }
}

// ---- the frames ----

/// Runs `warmup` then `frames` frames of `load` through `frame`, keeping the frames after the
/// warm-up, and what they measured. D4 waits `pause` between frames and, given a ramp target
/// (not for the sequential witness, which has one thread), watches the arrivals of that many
/// threads.
fn frames(
    load: Load,
    shape: &Shape,
    ramp_target: Option<usize>,
    frame: &mut dyn FnMut(Watch),
) -> Value {
    let rest = load == Load::D4;
    let ramp = if rest { ramp_target } else { None };
    let mut frame_ns = Vec::with_capacity(shape.frames);
    let mut allocated = Vec::with_capacity(shape.frames);
    let mut ramp_ns = Vec::with_capacity(shape.frames);
    let mut ramp_not_reached = 0_usize;
    let watch = if ramp.is_some() {
        Watch::Arrivals
    } else {
        Watch::Nothing
    };
    TARGET.store(ramp.unwrap_or(0), Ordering::Relaxed);
    for index in 0..shape.warmup + shape.frames {
        if rest {
            std::thread::sleep(shape.pause);
            FRAME.fetch_add(1, Ordering::Relaxed);
            ARRIVED.store(0, Ordering::Relaxed);
            RAMP_END_NS.store(0, Ordering::Relaxed);
        }
        let before = allocations();
        let start_ns = now_ns();
        frame(watch);
        let took = now_ns() - start_ns;
        let after = allocations();
        if index >= shape.warmup {
            frame_ns.push(took as f64);
            allocated.push((after - before) as f64);
            if ramp.is_some() {
                match RAMP_END_NS.load(Ordering::Acquire) {
                    0 => ramp_not_reached += 1,
                    end => ramp_ns.push(end.saturating_sub(start_ns) as f64),
                }
            }
        }
    }
    let frames_allocating = allocated.iter().filter(|a| **a > 0.0).count();
    let mut result = json!({
        fields::LOAD: load.name(),
        fields::FRAME_NS: summary(&mut frame_ns),
        fields::ALLOCATIONS_PER_FRAME: summary(&mut allocated),
        fields::FRAMES_WITH_ALLOCATIONS: frames_allocating,
    });
    if let Some(ramp_target) = ramp {
        result["ramp_target_threads"] = json!(ramp_target);
        result["ramp_ns"] = summary(&mut ramp_ns);
        result["ramp_not_reached"] = json!(ramp_not_reached);
    }
    result
}

/// The classes read back by the leaves of one pass, once per pool, and the number of threads
/// seen.
fn classes_seen() -> Value {
    let seen = NEXT_SLOT.load(Ordering::Relaxed).min(SLOTS);
    let mut names: Vec<&str> = CLASS_OF_SLOT[..seen]
        .iter()
        // Each stored from an `isize` (a slot never written: "other").
        .map(|c| bench_runner::class_name(c.load(Ordering::Relaxed) as isize))
        .collect();
    names.sort_unstable();
    json!({ "threads_seen": seen, fields::CLASSES: names })
}

fn reset_classes() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
    NEXT_SLOT.store(0, Ordering::Relaxed);
    for c in &CLASS_OF_SLOT {
        c.store(i64::MIN, Ordering::Relaxed);
    }
}

/// Begins the posing passes of a pool: a new generation. Each thread poses once per generation
/// (`POSED_IN`), and a fresh thread's mark starts at 0: while the generation has not moved from
/// 0 (the first pool of a launch), the passes would take every thread as posed already.
fn begin_posing() {
    reset_classes();
}

/// The classes read back by one pass of `pass` (a frame of D1 whose leaves read them), outside
/// the measure.
fn read_classes(pass: impl FnOnce()) -> Value {
    reset_classes();
    pass();
    classes_seen()
}

/// One candidate at `threads` threads, every asked load, on a fresh interactive driver; D4
/// watches until `min(threads, ramp_threads)` threads work.
fn candidate(
    name: &str,
    threads: usize,
    loads: &[Load],
    shape: &Shape,
    ramp_threads: usize,
) -> Result<Value, String> {
    let ramp_target = Some(threads.min(ramp_threads));
    if name.starts_with(fields::FORTE) && threads > FORTE_MOST_MEMBERS {
        return Ok(json!({
            fields::CANDIDATE: name,
            fields::THREADS: threads,
            fields::NOT_RUN: format!("a pool of forte holds at most {FORTE_MOST_MEMBERS} threads"),
        }));
    }
    // The loads this candidate runs.
    let d3_only = D3_ONLY.contains(&name);
    let runs = |load: &Load| !d3_only || *load == Load::D3;
    let settle = || {
        if SETTLED.contains(&name) {
            std::thread::sleep(shape.settle);
        }
    };
    std::thread::scope(|scope| {
        scope
            .spawn(move || -> Result<Value, String> {
                let posed = platform::pose(Class::Interactive);
                let driver_class = bench_runner::thread_class();
                let mut data = Data::new(shape);
                let mut results = Vec::new();
                // The classes read back by the pool's threads before the timed frames and after;
                // the posing passes a pool without a hook took (chili).
                let (mut classes, mut classes_at_end) = (Value::Null, Value::Null);
                let mut posing = Value::Null;
                let mut not_posed = 0;
                begin_candidate();
                match name {
                    fields::SEQUENTIAL => {
                        for &load in loads {
                            results.push(frames(load, shape, None, &mut |_| {
                                seq_frame(load, &mut data, shape);
                            }));
                        }
                    }
                    fields::RAYON_CORE | fields::RAYON_CORE_SCOPE => {
                        let scoped = name == fields::RAYON_CORE_SCOPE;
                        let mut made = Vec::new();
                        let pool = rayon_core::ThreadPoolBuilder::new()
                            .num_threads(threads)
                            // Each thread of the pool poses the class of the engine's frame
                            // workers before it runs.
                            .spawn_handler(|thread| {
                                made.push(std::thread::Builder::new().spawn(move || {
                                    pose_pool_thread();
                                    thread.run();
                                })?);
                                Ok(())
                            })
                            .build()
                            .map_err(|e| e.to_string())?;
                        // `build` does not wait for its threads (rayon-core 1.13 primes only the
                        // global pool): a thread scheduled late would pose its class, and set
                        // itself up as a worker, both allocating, inside kept frames, and those
                        // frames would run with fewer threads. A broadcast returns only once each
                        // thread of the pool has run it, and a thread runs it only from its loop,
                        // so after its pose (made before `thread.run()`): every thread has posed
                        // its class and is in its loop, with no counter of its own needed.
                        pool.broadcast(|_| ());
                        // Then leave the pool without work, untimed, long enough for each thread
                        // to go to sleep once (rayon-core 1.13 yields 33 times, then waits on its
                        // own lock and condition): the lock and the condition of a thread are
                        // made on their first use, allocating, and a thread that never slept in
                        // the warm-up would make them inside a kept frame.
                        settle();
                        pool.install(|| {
                            classes = read_classes(|| {
                                rayon_frame(Load::D1, &mut data, shape, Watch::Classes, false);
                            });
                            for load in loads.iter().copied().filter(runs) {
                                results.push(frames(load, shape, ramp_target, &mut |watch| {
                                    rayon_frame(load, &mut data, shape, watch, scoped);
                                }));
                            }
                            classes_at_end = read_classes(|| {
                                rayon_frame(Load::D1, &mut data, shape, Watch::Classes, false);
                            });
                        });
                        drop(pool);
                        for handle in made {
                            handle
                                .join()
                                .map_err(|_| "a thread of rayon-core panicked".to_owned())?;
                        }
                    }
                    fields::FORTE | fields::FORTE_SCOPE => {
                        let scoped = name == fields::FORTE_SCOPE;
                        // The driver joins the pool as one of its members: one worker fewer.
                        FORTE.resize_to(threads - 1);
                        FORTE.with_worker(|worker| {
                            // forte has no hook on its own threads, but a broadcast runs once on
                            // each member, the driver among them, and waits for all: each poses
                            // the class there, outside the measure.
                            begin_posing();
                            let _each = worker.broadcast(|_| note(Watch::Pose));
                            let threads_posed = POSED_THREADS.load(Ordering::Relaxed);
                            not_posed = threads.saturating_sub(threads_posed);
                            posing = json!({ "by": "a broadcast of forte, once on each member", "threads_posed": threads_posed });
                            settle();
                            classes = read_classes(|| {
                                forte_frame(worker, Load::D1, &mut data, shape, Watch::Classes, false);
                            });
                            for load in loads.iter().copied().filter(runs) {
                                results.push(frames(load, shape, ramp_target, &mut |watch| {
                                    forte_frame(worker, load, &mut data, shape, watch, scoped);
                                }));
                            }
                            classes_at_end = read_classes(|| {
                                forte_frame(worker, Load::D1, &mut data, shape, Watch::Classes, false);
                            });
                        });
                        FORTE.depopulate();
                    }
                    fields::BEVY_TASKS => {
                        // The driver runs tasks of the pool while it waits for its scope: one
                        // thread of the pool fewer.
                        let pool_threads = threads - 1;
                        begin_posing();
                        // Each thread of the pool poses the class before it runs, by the hook
                        // bevy_tasks gives (`on_thread_spawn`).
                        let pool = bevy_tasks::TaskPoolBuilder::new()
                            .num_threads(pool_threads)
                            .on_thread_spawn(|| note(Watch::Pose))
                            .build();
                        // `build` does not wait for its threads: until each has posed its class,
                        // outside the measure (a pose allocates, and a thread scheduled late
                        // would pose inside kept frames).
                        while POSED_THREADS.load(Ordering::Relaxed) < pool_threads {
                            std::thread::yield_now();
                        }
                        // The driver posed its class already: no pass reaches the others.
                        let threads_posed = POSED_THREADS.load(Ordering::Relaxed);
                        not_posed = pool_threads.saturating_sub(threads_posed);
                        posing = json!({ "by": "the hook on_thread_spawn of bevy_tasks, on each thread of the pool", "threads_posed": threads_posed });
                        settle();
                        classes = read_classes(|| {
                            bevy_frame(&pool, Load::D1, &mut data, shape, Watch::Classes);
                        });
                        for load in loads.iter().copied().filter(runs) {
                            results.push(frames(load, shape, ramp_target, &mut |watch| {
                                bevy_frame(&pool, load, &mut data, shape, watch);
                            }));
                        }
                        classes_at_end = read_classes(|| {
                            bevy_frame(&pool, Load::D1, &mut data, shape, Watch::Classes);
                        });
                        drop(pool);
                    }
                    fields::CHILI => {
                        let count = NonZero::new(threads).ok_or("threads must be positive")?;
                        let config = chili::Config {
                            thread_count: Some(count),
                            ..chili::Config::default()
                        };
                        // `with_config` waits on a barrier until each of its workers runs; its
                        // heartbeat thread is spawned before it returns. Nothing of chili's start
                        // is left to fall in kept frames, past the posing passes below.
                        let pool = chili::ThreadPool::with_config(config);
                        let mut s = pool.scope();
                        // chili 0.2.1 has no hook on its own threads: frames of D1 run, outside
                        // the measure, each leaf posing the class on its thread once, until
                        // every thread of the pool has posed it or the passes run out.
                        begin_posing();
                        let mut passes = 0;
                        while POSED_THREADS.load(Ordering::Relaxed) < threads
                            && passes < shape.pose_passes
                        {
                            chili_frame(&mut s, Load::D1, &mut data, shape, Watch::Pose);
                            passes += 1;
                        }
                        let threads_posed = POSED_THREADS.load(Ordering::Relaxed);
                        // A thread of chili's pool that no posing pass reached was not put in
                        // the class, and its workers do not inherit the driver's.
                        not_posed = threads.saturating_sub(threads_posed);
                        posing = json!({
                            "passes": passes,
                            "most_passes": shape.pose_passes,
                            "threads_posed": threads_posed,
                            // chili's heartbeat thread runs no leaf and gives no hook: neither
                            // posed nor read back, it stays in the class it was made in.
                            fields::HEARTBEAT_THREAD_CLASS: CHILI_HEARTBEAT_CLASS,
                        });
                        classes = read_classes(|| {
                            chili_frame(&mut s, Load::D1, &mut data, shape, Watch::Classes);
                        });
                        for load in loads.iter().copied().filter(runs) {
                            results.push(frames(load, shape, ramp_target, &mut |watch| {
                                chili_frame(&mut s, load, &mut data, shape, watch);
                            }));
                        }
                        classes_at_end = read_classes(|| {
                            chili_frame(&mut s, Load::D1, &mut data, shape, Watch::Classes);
                        });
                        drop(s);
                        drop(pool);
                    }
                    other => return Err(bench_runner::unknown(fields::CANDIDATE, other)),
                }
                black_box(&data.first);
                black_box(&data.second);
                black_box(&data.third);
                // The threads of the pool read in a class other than the driver's, interactive,
                // before the timed frames or after (none for the sequential witness, which has
                // no pool), and those of a pool without a hook on its threads that no posing
                // pass reached (chili), or that its broadcast or its hook did not reach (forte,
                // bevy_tasks).
                let in_another_class = threads_out_of_the_class(not_posed, threads);
                Ok(json!({
                    fields::CANDIDATE: name,
                    fields::THREADS: threads,
                    fields::POSE_FAILURES: usize::from(platform::pose_failed(&posed)),
                    fields::POOL_THREADS_IN_ANOTHER_CLASS: in_another_class,
                    "driver_posed": posed,
                    "driver_class_read": driver_class,
                    fields::POOL_CLASSES_READ: classes,
                    fields::POOL_CLASSES_READ_AT_END: classes_at_end,
                    "pool_pose_failures": POOL_POSE_FAILURES.load(Ordering::Relaxed),
                    fields::POSING_PASSES: posing,
                    fields::POOL_THREADS_NOT_POSED: not_posed,
                    // The distinct threads the readbacks and the posing passes saw, over all the
                    // passes (each given one index for the candidate): at most `threads`.
                    "pool_threads_seen": NEXT_THREAD.load(Ordering::Relaxed),
                    fields::LOADS: results,
                }))
            })
            .join()
            .map_err(|_| format!("{name} at {threads} threads panicked"))?
    })
}

pub fn run(args: &Args) -> Result<Value, String> {
    // The counts as the machine says them (DEC-148): numbers, `fast`, `all`.
    let machine = Machine::read();
    let asked: Vec<String> = args.values(fields::THREADS)?;
    let threads = machine.counts(&asked)?;
    let loads = args
        .values::<String>(fields::LOADS)?
        .iter()
        .map(|l| Load::named(l))
        .collect::<Result<Vec<_>, _>>()?;
    let candidates: Vec<String> = args.values(fields::CANDIDATES)?;
    let ramp_asked = args.text(fields::RAMP_THREADS)?;
    let ramp_threads = machine.count(ramp_asked)?;
    let seed: u64 = args.value(fields::SEED)?;
    let shape = Shape {
        chunk_len: args.value(fields::CHUNK_LEN)?,
        chunks: args.value(fields::CHUNKS)?,
        fmas: args.value(fields::FMAS)?,
        leaf_chunks: args.value(fields::LEAF_CHUNKS)?,
        chains: args.value(fields::CHAINS)?,
        chain_len: args.value(fields::CHAIN_LEN)?,
        pause: Duration::from_millis(args.value(fields::PAUSE_MS)?),
        frames: args.value(fields::FRAMES)?,
        warmup: args.value(fields::WARMUP_FRAMES)?,
        pose_passes: args.value(fields::POSE_PASSES)?,
        settle: Duration::from_millis(args.value(fields::SETTLE_MS_OPTION)?),
    };
    if shape.chunk_len == 0 || shape.chunks == 0 || shape.leaf_chunks == 0 || shape.chains == 0 {
        return Err("chunk-len, chunks, leaf-chunks and chains must be positive".into());
    }
    for c in &candidates {
        if !CANDIDATES.contains(&c.as_str()) {
            return Err(bench_runner::unknown(fields::CANDIDATE, c));
        }
    }
    let heartbeat = chili::Config::default().heartbeat_interval;
    // Every candidate at each of its thread counts, in the order drawn from the seed.
    let mut series: Vec<(&str, usize)> = candidates
        .iter()
        .flat_map(|c| {
            let counts: &[usize] = if c == fields::SEQUENTIAL {
                &[1]
            } else {
                &threads
            };
            counts.iter().map(move |&t| (c.as_str(), t))
        })
        .collect();
    SplitMix64::new(seed).shuffle(&mut series);
    let mut runs = Vec::new();
    for (c, t) in series {
        runs.push(candidate(c, t, &loads, &shape, ramp_threads)?);
    }
    Ok(json!({
        "elements_per_chunk": shape.chunk_len,
        fields::CHUNKS: shape.chunks,
        crate::stats::MULTIPLY_ADDS_PER_ELEMENT: shape.fmas,
        "chunks_per_leaf": shape.leaf_chunks,
        fields::CHAINS: shape.chains,
        "tasks_per_chain": shape.chain_len,
        "pause_between_frames_ms_d4": to_u64(shape.pause.as_millis()),
        fields::FRAMES: shape.frames,
        "warmup_frames": shape.warmup,
        fields::SETTLE_MS: to_u64(shape.settle.as_millis()),
        "settled_candidates": SETTLED,
        "chili_heartbeat_interval_us": to_u64(heartbeat.as_micros()),
        "forte_most_members": FORTE_MOST_MEMBERS,
        fields::THREADS_RESOLVED: machine.described(&asked, &threads),
        "ramp_threads": ramp_threads,
        "ramp_threads_asked": ramp_asked,
        fields::ORDER_SEED: seed,
        fields::ORDER: "the runs in the order they ran (drawn from the seed); the loads of a run in the order asked",
        fields::RUNS: runs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Shape {
        Shape {
            chunk_len: 16,
            chunks: 32,
            fmas: 4,
            leaf_chunks: 1,
            chains: 3,
            chain_len: 4,
            pause: Duration::from_millis(1),
            frames: 3,
            warmup: 1,
            pose_passes: 50,
            settle: Duration::from_millis(1),
        }
    }

    #[test]
    fn every_candidate_computes_the_sequential_result() {
        let shape = small();
        let mut expected = Data::new(&shape);
        seq_frame(Load::D2, &mut expected, &shape);
        let mut data = Data::new(&shape);
        let pool = rayon_core::ThreadPoolBuilder::new().num_threads(3).build();
        assert!(pool.is_ok());
        if let Ok(pool) = pool {
            pool.install(|| rayon_frame(Load::D2, &mut data, &shape, Watch::Nothing, false));
        }
        assert_eq!(data.second, expected.second);
        assert_eq!(data.third, expected.third);
        let mut data = Data::new(&shape);
        let pool = chili::ThreadPool::with_config(chili::Config {
            thread_count: NonZero::new(3),
            ..chili::Config::default()
        });
        let mut s = pool.scope();
        chili_frame(&mut s, Load::D2, &mut data, &shape, Watch::Nothing);
        assert_eq!(data.second, expected.second);
        assert_eq!(data.third, expected.third);
        // forte, on a pool of its own (the bench's static pool is the other test's).
        static CHECKED: forte::ThreadPool = forte::ThreadPool::new();
        CHECKED.resize_to(2);
        let mut data = Data::new(&shape);
        CHECKED.with_worker(|w| forte_frame(w, Load::D2, &mut data, &shape, Watch::Nothing, false));
        CHECKED.depopulate();
        assert_eq!(data.second, expected.second);
        assert_eq!(data.third, expected.third);
        let mut data = Data::new(&shape);
        let pool = bevy_tasks::TaskPoolBuilder::new().num_threads(2).build();
        bevy_frame(&pool, Load::D2, &mut data, &shape, Watch::Nothing);
        assert_eq!(data.second, expected.second);
        assert_eq!(data.third, expected.third);
    }

    #[test]
    fn halves_are_whole_chunks() {
        let shape = small();
        assert_eq!(middle(32 * 16, &shape), 16 * 16);
        assert_eq!(middle(3 * 16, &shape), 16);
        assert!(is_leaf(16, &shape));
        assert!(!is_leaf(32, &shape));
    }

    #[test]
    fn a_pool_thread_out_of_the_class_is_counted_once() {
        // Marks of each thread seen: (read in another class, posed by a pass).
        let count = |marks: &[(bool, bool)], not_posed, threads| {
            count_out_of_the_class(marks.iter().copied(), not_posed, threads)
        };
        // Two threads read in another class, whatever the passes that saw them: two.
        assert_eq!(count(&[(true, true), (false, true), (true, true)], 0, 4), 2);
        // A thread no pass posed, read in another class: once, not twice.
        assert_eq!(count(&[(true, false), (false, true)], 1, 4), 1);
        // A thread no pass posed and no pass read back: counted too.
        assert_eq!(count(&[(false, true), (false, true)], 2, 4), 2);
        // Never more than the threads of the pool.
        assert_eq!(count(&[(true, false), (true, true), (true, true)], 3, 3), 3);
        // The sequential witness: no pool, nothing seen.
        assert_eq!(count(&[], 0, 1), 0);
    }

    #[test]
    fn each_candidate_runs_every_load() {
        let shape = small();
        let loads = LOADS.to_vec();
        for c in CANDIDATES {
            let result = candidate(c, 2, &loads, &shape, 8);
            assert!(result.is_ok(), "{c}");
            // The driver posed its class; the threads of the pool read in another class, before
            // the timed frames and after, are counted.
            assert!(
                result.as_ref().is_ok_and(|r| r["pose_failures"] == 0),
                "{c}"
            );
            // One index per thread of the pool, kept across the passes: the distinct threads seen
            // are never more than the pool has (an index given again at each pass would be); and
            // each of chili's threads is either posed by a pass or counted as not posed.
            assert!(
                result
                    .as_ref()
                    .is_ok_and(|r| r["pool_threads_seen"].as_u64().is_some_and(|n| n <= 2)),
                "{c}: {:?}",
                result.as_ref().map(|r| r["pool_threads_seen"].clone())
            );
            if c == "chili" {
                assert!(
                    result.as_ref().is_ok_and(|r| {
                        r["posing_passes"]["threads_posed"]
                            .as_u64()
                            .zip(r["pool_threads_not_posed"].as_u64())
                            .is_some_and(|(posed, not_posed)| posed + not_posed == 2)
                    }),
                    "{c}"
                );
            }
            // forte's members pose it by a broadcast, the driver among them; bevy_tasks's
            // threads by its hook, the driver posed before.
            if c.starts_with("forte") || c == "bevy-tasks" {
                let posed_by_the_pool = if c == "bevy-tasks" { 1 } else { 2 };
                assert!(
                    result.as_ref().is_ok_and(|r| {
                        r["posing_passes"]["threads_posed"] == posed_by_the_pool
                            && r["pool_threads_not_posed"] == 0
                    }),
                    "{c}: {:?}",
                    result.as_ref().map(|r| r["posing_passes"].clone())
                );
            }
            // rayon-core's threads pose the class from the spawn handler: all read it back; so do
            // forte's and bevy_tasks's.
            if c.starts_with("rayon-core") || c.starts_with("forte") || c == "bevy-tasks" {
                assert!(
                    result
                        .as_ref()
                        .is_ok_and(|r| r["pool_threads_in_another_class"] == 0
                            && r["pool_pose_failures"] == 0),
                    "{c}: {:?}",
                    result.as_ref().map(|r| r["pool_classes_read"].clone())
                );
            }
            let d4 = result.ok().and_then(|r| {
                r["loads"]
                    .as_array()?
                    .iter()
                    .find(|l| l["load"] == "D4")
                    .cloned()
            });
            // The witness has one thread: no ramp; the pools watch theirs.
            if c == "sequential" {
                assert!(d4.is_some_and(|l| l.get("ramp_ns").is_none()));
            } else if !D3_ONLY.contains(&c) {
                assert!(d4.is_some_and(|l| l["ramp_target_threads"] == 2), "{c}");
            }
        }
    }

    #[test]
    fn forte_is_not_run_past_its_most_members() {
        let shape = small();
        let result = candidate("forte", FORTE_MOST_MEMBERS + 1, &LOADS, &shape, 8);
        assert!(result.is_ok_and(|r| r.get("not_run").is_some() && r.get("loads").is_none()));
    }
}
