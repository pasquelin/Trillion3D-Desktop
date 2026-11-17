//! Part B: the arenas of a task, against the global heap and a buffer that keeps its capacity.
//!
//! A frame: on each thread, K objects of S bytes, sixteen slices of a few KiB and one large
//! slice, then the reset of what holds them. Every thread is in the same frame: barriers open
//! and close it, as a frame of the engine would.

use crate::global::{self, Count};
use crate::harness::{Job, Params, Record, mib, split};
use crate::platform::memory;
use crate::{Timing, with_words};
use serde_json::json;
use std::hint::black_box;
use std::sync::{Barrier, PoisonError, RwLock};
use std::time::{Duration, Instant};

/// An object of `W` words: `8 × W` bytes, written whole when made.
#[derive(Clone, Copy)]
pub struct Obj<const W: usize>(pub [u64; W]);

impl<const W: usize> Obj<W> {
    #[inline]
    pub fn new(i: usize) -> Self {
        Self([i as u64; W])
    }
}

/// What a frame allocates on each thread.
pub struct Plan {
    objects: usize,
    /// The lengths of the slices, in bytes: the small ones, then the large one.
    slices: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Frames {
    per_run: usize,
    warmup: usize,
}

const CANDIDATES: [&str; 7] = [
    "bumpalo",
    "bumpalo-herd",
    "bump-scope",
    "bump-scope-pool",
    "blink-alloc",
    "heap-box",
    "kept-capacity",
];

/// The cases of part B, as one group: every candidate at every count, size and thread count.
pub fn cases<'a>(
    p: &Params,
    timing: &'a Timing,
    counting: bool,
) -> Result<Vec<(Record, Job<'a>)>, String> {
    let small = p.size("b_small_slices")?;
    let (low, high) = (p.size("b_small_slice_min")?, p.size("b_small_slice_max")?);
    if low > high {
        return Err("b_small_slice_min is above b_small_slice_max".into());
    }
    let mut slices: Vec<usize> = (0..small)
        .map(|j| low + (high - low) * j / small.saturating_sub(1).max(1))
        .collect();
    slices.push(p.size("b_large_slice")?);
    let frames = Frames {
        per_run: p.size(if counting {
            "b_count_frames"
        } else {
            "b_frames"
        })?,
        warmup: p.size("b_warmup_frames")?,
    };
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    for &objects in &p.sizes("b_counts")? {
        for &bytes in &p.sizes("b_sizes")? {
            for &threads in &p.sizes("b_threads")? {
                for candidate in CANDIDATES {
                    let params = json!({ "objects": objects, "bytes": bytes, "threads": threads });
                    let plan = Plan {
                        objects,
                        slices: slices.clone(),
                    };
                    let job = with_words!(bytes / 8, W, {
                        job::<W>(candidate, plan, threads, frames, timing)
                    })?;
                    out.push((Record::new("B", candidate, params), job));
                }
            }
        }
    }
    Ok(out)
}

/// The timings of one frame on one thread: objects, slices.
type Spent = (Duration, Duration);

fn job<'a, const W: usize>(
    candidate: &'static str,
    plan: Plan,
    threads: usize,
    frames: Frames,
    t: &'a Timing,
) -> Job<'a> {
    Box::new(move |record, round| {
        let frames = Frames {
            per_run: split(frames.per_run, t.rounds, round),
            warmup: frames.warmup,
        };
        let run = Run {
            plan: &plan,
            threads,
            frames,
        };
        let outcome = match candidate {
            "bumpalo" => run.drive(
                (),
                false,
                (0..threads).map(|_| bumpalo::Bump::new()).collect(),
                |_, bump, plan| {
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(bump.alloc(Obj::<W>::new(i)));
                    }
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        black_box(bump.alloc_slice_fill_copy(len, (j + 1) as u8));
                    }
                    (objects, start.elapsed() - objects)
                },
                |_| {},
                |bump| bump.reset(),
            ),
            "bumpalo-herd" => run.drive(
                bumpalo_herd::Herd::new(),
                true,
                (0..threads).map(|_| ()).collect(),
                |herd, (), plan| {
                    let member = herd.get();
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(member.alloc(Obj::<W>::new(i)));
                    }
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        black_box(member.alloc_slice_fill_copy(len, (j + 1) as u8));
                    }
                    (objects, start.elapsed() - objects)
                },
                bumpalo_herd::Herd::reset,
                |()| {},
            ),
            "bump-scope" => run.drive(
                (),
                false,
                (0..threads)
                    .map(|_| bump_scope::Bump::<bump_scope::alloc::Global>::new())
                    .collect(),
                |_, bump, plan| {
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(bump.alloc(Obj::<W>::new(i)).into_mut());
                    }
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        black_box(bump.alloc_slice_fill(len, (j + 1) as u8).into_mut());
                    }
                    (objects, start.elapsed() - objects)
                },
                |_| {},
                |bump| bump.reset(),
            ),
            "bump-scope-pool" => run.drive(
                bump_scope::BumpPool::<bump_scope::alloc::Global>::new(),
                true,
                (0..threads).map(|_| ()).collect(),
                |pool, (), plan| {
                    let bump = pool.get();
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(bump.alloc(Obj::<W>::new(i)).into_mut());
                    }
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        black_box(bump.alloc_slice_fill(len, (j + 1) as u8).into_mut());
                    }
                    (objects, start.elapsed() - objects)
                },
                bump_scope::BumpPool::reset,
                |()| {},
            ),
            "blink-alloc" => run.drive(
                blink_alloc::SyncBlinkAlloc::new(),
                true,
                (0..threads).map(|_| ()).collect(),
                |shared, (), plan| {
                    let blink = blink_alloc::Blink::new_in(shared.local());
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(blink.put(Obj::<W>::new(i)));
                    }
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        black_box(
                            blink
                                .emplace_no_drop()
                                .from_iter(std::iter::repeat_n((j + 1) as u8, len)),
                        );
                    }
                    (objects, start.elapsed() - objects)
                },
                blink_alloc::SyncBlinkAlloc::reset,
                |()| {},
            ),
            "heap-box" => run.drive(
                (),
                false,
                (0..threads)
                    .map(|_| (Vec::<Box<Obj<W>>>::new(), Vec::<Box<[u8]>>::new()))
                    .collect(),
                |_, (boxes, slices), plan| {
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        boxes.push(black_box(Box::new(Obj::<W>::new(i))));
                    }
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        slices.push(black_box(vec![(j + 1) as u8; len].into_boxed_slice()));
                    }
                    (objects, start.elapsed() - objects)
                },
                |_| {},
                |(boxes, slices)| {
                    boxes.clear();
                    slices.clear();
                },
            ),
            "kept-capacity" => run.drive(
                (),
                false,
                (0..threads)
                    .map(|_| (Vec::<Obj<W>>::new(), Vec::<u8>::new()))
                    .collect(),
                |_, (objects_kept, bytes), plan| {
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        objects_kept.push(Obj::<W>::new(i));
                    }
                    black_box(&mut *objects_kept);
                    let objects = start.elapsed();
                    for (j, &len) in plan.slices.iter().enumerate() {
                        bytes.resize(bytes.len() + len, (j + 1) as u8);
                    }
                    black_box(&mut *bytes);
                    (objects, start.elapsed() - objects)
                },
                |_| {},
                |(objects_kept, bytes)| {
                    objects_kept.clear();
                    bytes.clear();
                },
            ),
            other => return Err(format!("unknown candidate of part B: {other}")),
        }?;
        outcome.write(record, candidate, round);
        Ok(())
    })
}

struct Run<'p> {
    plan: &'p Plan,
    threads: usize,
    frames: Frames,
}

/// What the frames of one round gave.
#[derive(Default)]
struct Outcome {
    ns_per_object: Vec<f64>,
    slices_us: Vec<f64>,
    reset_us: Vec<f64>,
    /// Allocations of the global heap per frame, all threads together, when the build counts.
    allocations: Vec<f64>,
    bytes: Vec<f64>,
    footprint_kept_mib: f64,
    resident_kept_mib: f64,
    shared_reset: bool,
}

impl Outcome {
    fn write(self, record: &mut Record, candidate: &str, round: usize) {
        record.samples("ns_per_object", "ns", &self.ns_per_object);
        record.samples("slices_us_per_frame", "us", &self.slices_us);
        record.samples("reset_us_per_frame", "us", &self.reset_us);
        if !self.allocations.is_empty() {
            record.samples(
                "global_allocations_per_frame",
                "allocations",
                &self.allocations,
            );
        }
        if !self.bytes.is_empty() {
            record.samples("global_bytes_per_frame", "bytes", &self.bytes);
        }
        record.samples(
            "footprint_kept_after_reset_mib",
            "MiB",
            &[self.footprint_kept_mib],
        );
        record.samples(
            "resident_kept_after_reset_mib",
            "MiB",
            &[self.resident_kept_mib],
        );
        if round == 0 {
            record.note(json!({
                "reset": if self.shared_reset { "shared, by one thread" } else { "per thread" },
                "counter": global::COUNTER,
                "candidate": candidate,
            }));
        }
    }
}

/// One frame's count of the global heap: the allocations, and the bytes, the counter gives.
fn counted(count: Option<Count>) -> (Option<f64>, Option<f64>) {
    match count {
        None => (None, None),
        Some(c) => (c.allocations.map(|a| a as f64), c.bytes.map(|b| b as f64)),
    }
}

impl Run<'_> {
    /// Runs the frames. `shared` sits behind a lock that each frame reads; when
    /// `shared_reset`, thread 0 resets it (`reset_shared`) once all threads have allocated.
    /// Each thread resets its own `workers` entry (`reset_worker`). Memory is read before the
    /// first frame and after the last reset, while everything still lives: every candidate is
    /// made empty, its first chunk taken at its first allocation or, at most, a small one.
    fn drive<S: Send + Sync, W: Send>(
        &self,
        shared: S,
        shared_reset: bool,
        workers: Vec<W>,
        alloc: impl Fn(&S, &mut W, &Plan) -> Spent + Sync,
        reset_shared: impl Fn(&mut S) + Sync,
        reset_worker: impl Fn(&mut W) + Sync,
    ) -> Result<Outcome, String> {
        let before = memory();
        let shared = RwLock::new(shared);
        let mut workers = workers;
        let barrier = Barrier::new(self.threads);
        let total = self.frames.warmup + self.frames.per_run;
        let per_thread: Vec<ThreadOut> = std::thread::scope(|scope| {
            let handles: Vec<_> = workers
                .iter_mut()
                .enumerate()
                .map(|(k, worker)| {
                    let (shared, barrier, alloc, reset_shared, reset_worker) =
                        (&shared, &barrier, &alloc, &reset_shared, &reset_worker);
                    let plan = self.plan;
                    scope.spawn(move || {
                        let mut out = ThreadOut::with_capacity(self.frames.per_run);
                        for frame in 0..total {
                            barrier.wait();
                            let process_before = if k == 0 {
                                global::process_count()
                            } else {
                                None
                            };
                            barrier.wait();
                            let ((spent, reset), own) = global::thread_count(|| {
                                let spent = {
                                    let guard =
                                        shared.read().unwrap_or_else(PoisonError::into_inner);
                                    alloc(&guard, worker, plan)
                                };
                                barrier.wait();
                                let start = Instant::now();
                                reset_worker(worker);
                                if k == 0 && shared_reset {
                                    let mut guard =
                                        shared.write().unwrap_or_else(PoisonError::into_inner);
                                    reset_shared(&mut guard);
                                }
                                (spent, start.elapsed())
                            });
                            barrier.wait();
                            let process = match (k, global::process_count(), process_before) {
                                (0, Some(now), Some(then)) => Some(now.since(&then)),
                                _ => None,
                            };
                            if frame < self.frames.warmup {
                                continue;
                            }
                            let (objects, slices) = spent;
                            out.ns_per_object
                                .push(objects.as_nanos() as f64 / plan.objects.max(1) as f64);
                            out.slices_us.push(slices.as_secs_f64() * 1e6);
                            if !shared_reset || k == 0 {
                                out.reset_us.push(reset.as_secs_f64() * 1e6);
                            }
                            let (a, b) = counted(own.or(process));
                            out.allocations.extend(a);
                            out.bytes.extend(b);
                        }
                        out
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .map_err(|_| "a thread of part B panicked".to_owned())
                })
                .collect::<Result<_, _>>()
        })?;
        let after = memory();
        let mut outcome = Outcome {
            shared_reset,
            ..Outcome::default()
        };
        // Per frame, the counts by thread add up; a count of the whole process is thread 0's.
        let frames = self.frames.per_run;
        let by_thread = global::process_count().is_none();
        for (k, out) in per_thread.iter().enumerate() {
            outcome.ns_per_object.extend(&out.ns_per_object);
            outcome.slices_us.extend(&out.slices_us);
            outcome.reset_us.extend(&out.reset_us);
            if k == 0 || by_thread {
                for (target, source) in [
                    (&mut outcome.allocations, &out.allocations),
                    (&mut outcome.bytes, &out.bytes),
                ] {
                    if source.len() != frames {
                        continue;
                    }
                    if target.is_empty() {
                        target.extend(source);
                    } else {
                        for (t, s) in target.iter_mut().zip(source) {
                            *t += s;
                        }
                    }
                }
            }
        }
        let delta = |a: Option<u64>, b: Option<u64>| match (a, b) {
            (Some(a), Some(b)) => mib(a) - mib(b),
            _ => f64::NAN,
        };
        outcome.footprint_kept_mib = delta(after.footprint, before.footprint);
        outcome.resident_kept_mib = delta(after.resident, before.resident);
        drop(workers);
        drop(shared);
        Ok(outcome)
    }
}

struct ThreadOut {
    ns_per_object: Vec<f64>,
    slices_us: Vec<f64>,
    reset_us: Vec<f64>,
    allocations: Vec<f64>,
    bytes: Vec<f64>,
}

impl ThreadOut {
    fn with_capacity(frames: usize) -> Self {
        Self {
            ns_per_object: Vec::with_capacity(frames),
            slices_us: Vec::with_capacity(frames),
            reset_us: Vec::with_capacity(frames),
            allocations: Vec::with_capacity(frames),
            bytes: Vec::with_capacity(frames),
        }
    }
}
