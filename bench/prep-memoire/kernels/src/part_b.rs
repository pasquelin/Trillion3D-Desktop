//! Part B: the arenas of a task, against the global heap and a buffer that keeps its capacity.
//!
//! A frame: on each thread, K objects of S bytes, sixteen slices of a few KiB and one large
//! slice, then the reset of what holds them. Every thread is in the same frame: barriers open
//! and close it, as a frame of the engine would.

use crate::fields;
use crate::global::{self, Count};
use crate::harness::{Job, OwnLine, Record, difference_mib, own_lines, split};
use crate::platform::memory;
use crate::{Timing, with_words};
use bench_runner::ParamsReader;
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
pub struct Plan<'a> {
    objects: usize,
    /// The lengths of the slices, in bytes: the small ones, then the large one.
    slices: Vec<usize>,
    /// The bytes every slice is copied from ([`source`]): every candidate makes its slices the
    /// same way, by one copy.
    source: &'a [u8],
}

#[derive(Clone, Copy)]
struct Frames {
    per_run: usize,
    warmup: usize,
    /// Frames whose resets (and takings of a shared arena) are added up into one sample: one
    /// of them alone lasts less than a few steps of the clock.
    per_sample: usize,
}

impl Frames {
    /// The frames a sample of the resets adds up in a round: `per_sample`, or all the frames of
    /// the round when they are fewer. Every sample holds as many: the frames left after the
    /// last whole sample are not written.
    fn per_sample_made(&self) -> usize {
        self.per_run.min(self.per_sample).max(1)
    }
}

const CANDIDATES: [&str; 7] = [
    fields::BUMPALO,
    fields::BUMPALO_HERD,
    fields::BUMP_SCOPE,
    fields::BUMP_SCOPE_POOL,
    fields::BLINK_ALLOC,
    fields::HEAP_BOX,
    fields::KEPT_CAPACITY,
];

/// The lengths of the slices of a frame, in bytes: the small ones, then the large one.
fn slice_lengths(p: &ParamsReader) -> Result<Vec<usize>, String> {
    let small = p.count(fields::B_SMALL_SLICES)?;
    let (low, high) = (
        p.count(fields::B_SMALL_SLICE_MIN)?,
        p.count(fields::B_SMALL_SLICE_MAX)?,
    );
    if low > high {
        return Err("b_small_slice_min is above b_small_slice_max".into());
    }
    let mut slices: Vec<usize> = (0..small)
        .map(|j| low + (high - low) * j / small.saturating_sub(1).max(1))
        .collect();
    slices.push(p.count(fields::B_LARGE_SLICE)?);
    Ok(slices)
}

/// The bytes every slice of part B is copied from, as long as the longest slice: made once per
/// launch, before any frame, and lent to every case.
pub fn source(p: &ParamsReader) -> Result<Vec<u8>, String> {
    let longest = slice_lengths(p)?.into_iter().max().unwrap_or(0);
    // Non-zero bytes, so that no page of a copy can stay a page of zeros.
    Ok((0..longest).map(|i| (i % 255 + 1) as u8).collect())
}

/// The cases of part B, as one group: every candidate at every count, size and thread count,
/// their slices copied from `source` ([`source`]).
pub fn cases<'a>(
    p: &ParamsReader,
    timing: &'a Timing,
    source: &'a [u8],
    counting: bool,
) -> Result<Vec<(Record, Job<'a>)>, String> {
    let slices = slice_lengths(p)?;
    if slices.iter().any(|&len| len > source.len()) {
        return Err("part B: a slice is longer than the source of the slices".into());
    }
    let frames = Frames {
        per_run: p.count(if counting {
            fields::B_COUNT_FRAMES
        } else {
            fields::B_FRAMES
        })?,
        warmup: p.count(fields::B_WARMUP_FRAMES)?,
        per_sample: p.count(fields::B_FRAMES_PER_RESET_SAMPLE)?.max(1),
    };
    let (sizes, thread_counts) = (p.counts(fields::B_SIZES)?, p.counts(fields::B_THREADS)?);
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    for &objects in &p.counts(fields::B_COUNTS)? {
        for &bytes in &sizes {
            for &threads in &thread_counts {
                for candidate in CANDIDATES {
                    let params = json!({ "objects": objects, fields::BYTES: bytes, fields::THREADS: threads });
                    let plan = Plan {
                        objects,
                        slices: slices.clone(),
                        source,
                    };
                    let job = with_words!(bytes / 8, W, {
                        job::<W>(candidate, plan, threads, frames, timing)
                    })?;
                    out.push((Record::new(fields::B, candidate, params), job));
                }
            }
        }
    }
    Ok(out)
}

/// The timings of one frame on one thread: the objects, the slices, and the taking and giving
/// back of a member of a shared arena (zero for an arena the thread owns).
struct Spent {
    objects: Duration,
    slices: Duration,
    member: Duration,
}

fn job<'a, const W: usize>(
    candidate: &'static str,
    plan: Plan<'a>,
    threads: usize,
    frames: Frames,
    t: &'a Timing,
) -> Job<'a> {
    Box::new(move |record, round| {
        let frames = Frames {
            per_run: split(frames.per_run, t.rounds, round),
            ..frames
        };
        let run = Run {
            plan: &plan,
            threads,
            frames,
        };
        let outcome = match candidate {
            fields::BUMPALO => run.drive(
                (),
                false,
                (0..threads).map(|_| bumpalo::Bump::new()).collect(),
                |_, bump, plan| {
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(bump.alloc(Obj::<W>::new(i)));
                    }
                    let objects = start.elapsed();
                    for &len in &plan.slices {
                        black_box(bump.alloc_slice_copy(&plan.source[..len]));
                    }
                    Spent {
                        objects,
                        slices: start.elapsed() - objects,
                        member: Duration::ZERO,
                    }
                },
                |_| {},
                |bump| bump.reset(),
            ),
            fields::BUMPALO_HERD => run.drive(
                bumpalo_herd::Herd::new(),
                true,
                vec![(); threads],
                |herd, (), plan| {
                    let taken = Instant::now();
                    let member = herd.get();
                    let take = taken.elapsed();
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(member.alloc(Obj::<W>::new(i)));
                    }
                    let objects = start.elapsed();
                    for &len in &plan.slices {
                        black_box(member.alloc_slice_copy(&plan.source[..len]));
                    }
                    let slices = start.elapsed() - objects;
                    let given = Instant::now();
                    drop(member);
                    Spent {
                        objects,
                        slices,
                        member: take + given.elapsed(),
                    }
                },
                bumpalo_herd::Herd::reset,
                |()| {},
            ),
            fields::BUMP_SCOPE => run.drive(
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
                    for &len in &plan.slices {
                        black_box(bump.alloc_slice_copy(&plan.source[..len]).into_mut());
                    }
                    Spent {
                        objects,
                        slices: start.elapsed() - objects,
                        member: Duration::ZERO,
                    }
                },
                |_| {},
                |bump| bump.reset(),
            ),
            fields::BUMP_SCOPE_POOL => run.drive(
                bump_scope::BumpPool::<bump_scope::alloc::Global>::new(),
                true,
                vec![(); threads],
                |pool, (), plan| {
                    let taken = Instant::now();
                    let bump = pool.get();
                    let take = taken.elapsed();
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(bump.alloc(Obj::<W>::new(i)).into_mut());
                    }
                    let objects = start.elapsed();
                    for &len in &plan.slices {
                        black_box(bump.alloc_slice_copy(&plan.source[..len]).into_mut());
                    }
                    let slices = start.elapsed() - objects;
                    let given = Instant::now();
                    drop(bump);
                    Spent {
                        objects,
                        slices,
                        member: take + given.elapsed(),
                    }
                },
                bump_scope::BumpPool::reset,
                |()| {},
            ),
            fields::BLINK_ALLOC => run.drive(
                blink_alloc::SyncBlinkAlloc::new(),
                true,
                vec![(); threads],
                |shared, (), plan| {
                    let taken = Instant::now();
                    let blink = blink_alloc::Blink::new_in(shared.local());
                    let take = taken.elapsed();
                    let start = Instant::now();
                    for i in 0..plan.objects {
                        black_box(blink.put(Obj::<W>::new(i)));
                    }
                    let objects = start.elapsed();
                    for &len in &plan.slices {
                        black_box(blink.copy_slice(&plan.source[..len]));
                    }
                    let slices = start.elapsed() - objects;
                    let given = Instant::now();
                    drop(blink);
                    Spent {
                        objects,
                        slices,
                        member: take + given.elapsed(),
                    }
                },
                blink_alloc::SyncBlinkAlloc::reset,
                |()| {},
            ),
            fields::HEAP_BOX => run.drive(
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
                    for &len in &plan.slices {
                        slices.push(black_box(Box::<[u8]>::from(&plan.source[..len])));
                    }
                    Spent {
                        objects,
                        slices: start.elapsed() - objects,
                        member: Duration::ZERO,
                    }
                },
                |_| {},
                |(boxes, slices)| {
                    boxes.clear();
                    slices.clear();
                },
            ),
            fields::KEPT_CAPACITY => run.drive(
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
                    for &len in &plan.slices {
                        bytes.extend_from_slice(&plan.source[..len]);
                    }
                    black_box(&mut *bytes);
                    Spent {
                        objects,
                        slices: start.elapsed() - objects,
                        member: Duration::ZERO,
                    }
                },
                |_| {},
                |(objects_kept, bytes)| {
                    objects_kept.clear();
                    bytes.clear();
                },
            ),
            other => return Err(format!("unknown candidate of part B: {other}")),
        }?;
        outcome.write(record, candidate, round, &frames, &plan, t.clock_step_ns);
        Ok(())
    })
}

struct Run<'p> {
    plan: &'p Plan<'p>,
    threads: usize,
    frames: Frames,
}

/// What the frames of one round gave.
#[derive(Default)]
struct Outcome {
    ns_per_object: Vec<f64>,
    slices_us: Vec<f64>,
    /// Per sample: the resets of [`Frames::per_sample_made`] frames added up, divided by them.
    reset_us: Vec<f64>,
    /// Per sample, for a shared arena: the takings and givings back of a member, likewise.
    member_us: Vec<f64>,
    /// Allocations of the global heap per frame, all threads together, when the build counts.
    allocations: Vec<f64>,
    bytes: Vec<f64>,
    footprint_kept_mib: f64,
    resident_kept_mib: f64,
    /// Bytes of the global heap still live after the round, less before it, when the build
    /// counts the whole process.
    live_bytes_kept: Option<i64>,
    shared_reset: bool,
}

impl Outcome {
    fn write(
        self,
        record: &mut Record,
        candidate: &str,
        round: usize,
        frames: &Frames,
        plan: &Plan<'_>,
        step: f64,
    ) {
        // Each a timing of the objects of one thread in one frame, and of its slices.
        record.samples(fields::NS_PER_OBJECT, "ns", &self.ns_per_object);
        record.resolution(fields::NS_PER_OBJECT, step / plan.objects.max(1) as f64);
        record.samples(fields::SLICES_US_PER_FRAME, "us", &self.slices_us);
        record.resolution(fields::SLICES_US_PER_FRAME, step / 1e3);
        record.samples(fields::RESET_US_PER_FRAME, "us", &self.reset_us);
        // A sample adds up the durations of its frames, each a whole number of steps.
        let summed = step / 1e3 / frames.per_sample_made() as f64;
        record.resolution(fields::RESET_US_PER_FRAME, summed);
        if self.shared_reset {
            record.samples(fields::MEMBER_TAKE_AND_GIVE_BACK, "us", &self.member_us);
            record.resolution(fields::MEMBER_TAKE_AND_GIVE_BACK, summed);
        }
        if !self.allocations.is_empty() {
            record.samples(
                fields::GLOBAL_ALLOCATIONS_PER_FRAME,
                "allocations",
                &self.allocations,
            );
        }
        if !self.bytes.is_empty() {
            record.samples(fields::GLOBAL_BYTES_PER_FRAME, fields::BYTES, &self.bytes);
        }
        record.samples(
            fields::FOOTPRINT_KEPT_AFTER_RESET,
            "MiB",
            &[self.footprint_kept_mib],
        );
        record.samples(
            fields::RESIDENT_KEPT_AFTER_RESET,
            "MiB",
            &[self.resident_kept_mib],
        );
        if let Some(live) = self.live_bytes_kept {
            record.samples(
                fields::LIVE_BYTES_KEPT_AFTER_RESET,
                fields::BYTES,
                &[live as f64],
            );
        }
        if round == 0 {
            record.note(json!({
                "reset": if self.shared_reset { "shared, by one thread" } else { "per thread" },
                "counter": global::COUNTER,
                fields::CANDIDATE: candidate,
            }));
        }
        // The frames of a round are split between the rounds: so may be those of a sample.
        record.note(json!({
            "round": round,
            "frames_per_reset_sample": frames.per_sample_made(),
        }));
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
    /// `shared_reset`, thread 0 resets it (`reset_shared`) once all threads have allocated,
    /// the lock taken before its timing starts. Each thread resets its own `workers` entry
    /// (`reset_worker`). Memory is read before the first frame and after the last reset, while
    /// everything still lives: every candidate is made empty, its first chunk taken at its
    /// first allocation or, at most, a small one; what the threads write their timings in is
    /// made before the first reading.
    fn drive<S: Send + Sync, W: Send>(
        &self,
        shared: S,
        shared_reset: bool,
        workers: Vec<W>,
        alloc: impl Fn(&S, &mut W, &Plan<'_>) -> Spent + Sync,
        reset_shared: impl Fn(&mut S) + Sync,
        reset_worker: impl Fn(&mut W) + Sync,
    ) -> Result<Outcome, String> {
        let (mut workers, mut outs) = per_thread(workers, &self.frames);
        let live_before = global::live_bytes();
        let before = memory();
        // Apart from the lock's own state, which every frame writes.
        let shared = RwLock::new(OwnLine(shared));
        let barrier = Barrier::new(self.threads);
        let total = self.frames.warmup + self.frames.per_run;
        std::thread::scope(|scope| {
            let handles: Vec<_> = workers
                .iter_mut()
                .zip(outs.iter_mut())
                .enumerate()
                .map(|(k, (worker, out))| {
                    let (shared, barrier, alloc, reset_shared, reset_worker) =
                        (&shared, &barrier, &alloc, &reset_shared, &reset_worker);
                    let (plan, frames) = (self.plan, self.frames);
                    let group = frames.per_sample_made();
                    scope.spawn(move || {
                        let (mut reset_sum, mut member_sum, mut summed) =
                            (Duration::ZERO, Duration::ZERO, 0usize);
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
                                // The lock of a shared reset is taken before the timing.
                                let mut guard = (k == 0 && shared_reset).then(|| {
                                    shared.write().unwrap_or_else(PoisonError::into_inner)
                                });
                                let start = Instant::now();
                                reset_worker(worker);
                                if let Some(guard) = guard.as_mut() {
                                    reset_shared(guard);
                                }
                                let reset = start.elapsed();
                                drop(guard);
                                (spent, reset)
                            });
                            barrier.wait();
                            // Only thread 0 took a count before the frame: only it reads again.
                            let process = process_before.and_then(|then| {
                                global::process_count().map(|now| now.since(&then))
                            });
                            if frame < frames.warmup {
                                continue;
                            }
                            out.ns_per_object
                                .push(spent.objects.as_nanos() as f64 / plan.objects.max(1) as f64);
                            out.slices_us.push(spent.slices.as_secs_f64() * 1e6);
                            reset_sum += reset;
                            member_sum += spent.member;
                            summed += 1;
                            // The frames left after the last whole sample close none.
                            if summed == group {
                                let per = |d: Duration| d.as_secs_f64() * 1e6 / summed as f64;
                                if !shared_reset || k == 0 {
                                    out.reset_us.push(per(reset_sum));
                                }
                                if shared_reset {
                                    out.member_us.push(per(member_sum));
                                }
                                (reset_sum, member_sum, summed) =
                                    (Duration::ZERO, Duration::ZERO, 0);
                            }
                            let (a, b) = counted(own.or(process));
                            out.allocations.extend(a);
                            out.bytes.extend(b);
                        }
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .map_err(|_| "a thread of part B panicked".to_owned())
                })
                .collect::<Result<Vec<()>, _>>()
        })?;
        let after = memory();
        let live_after = global::live_bytes();
        let mut outcome = Outcome {
            shared_reset,
            ..Outcome::default()
        };
        // Per frame, the counts by thread add up; a count of the whole process is thread 0's.
        let frames = self.frames.per_run;
        let by_thread = global::process_count().is_none();
        for (k, out) in outs.iter().enumerate() {
            outcome.ns_per_object.extend(&out.ns_per_object);
            outcome.slices_us.extend(&out.slices_us);
            outcome.reset_us.extend(&out.reset_us);
            outcome.member_us.extend(&out.member_us);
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
        outcome.footprint_kept_mib = difference_mib(after.footprint, before.footprint);
        outcome.resident_kept_mib = difference_mib(after.resident, before.resident);
        outcome.live_bytes_kept = live_after.zip(live_before).map(|(a, b)| a - b);
        drop(workers);
        drop(shared);
        Ok(outcome)
    }
}

/// Each thread's worker, and what it writes its timings in, on lines of their own, for every
/// candidate alike: side by side, the headers of the `Vec`s of `heap-box` and `kept-capacity`
/// (48 bytes a worker) shared lines between threads, and each `push` writes its length there.
fn per_thread<W>(workers: Vec<W>, frames: &Frames) -> (Vec<OwnLine<W>>, Vec<OwnLine<ThreadOut>>) {
    let outs = own_lines((0..workers.len()).map(|_| ThreadOut::with_capacity(frames)));
    (own_lines(workers), outs)
}

/// What one thread writes its timings in, made before the first reading of memory.
struct ThreadOut {
    ns_per_object: Vec<f64>,
    slices_us: Vec<f64>,
    reset_us: Vec<f64>,
    member_us: Vec<f64>,
    allocations: Vec<f64>,
    bytes: Vec<f64>,
}

impl ThreadOut {
    fn with_capacity(frames: &Frames) -> Self {
        let samples = frames.per_run / frames.per_sample_made();
        Self {
            ns_per_object: Vec::with_capacity(frames.per_run),
            slices_us: Vec::with_capacity(frames.per_run),
            reset_us: Vec::with_capacity(samples),
            member_us: Vec::with_capacity(samples),
            allocations: Vec::with_capacity(frames.per_run),
            bytes: Vec::with_capacity(frames.per_run),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{each_alone as alone, neighbours_share_a_line};

    const FRAMES: Frames = Frames {
        per_run: 4,
        warmup: 1,
        per_sample: 2,
    };

    #[test]
    fn no_two_threads_share_a_line() {
        // The workers of the two witnesses, bare, share lines between threads (their `Vec`
        // headers, 48 bytes a thread, side by side); in their own lines, none does, nor what
        // the threads write their timings in.
        type Boxes = (Vec<Box<Obj<2>>>, Vec<Box<[u8]>>);
        type Kept = (Vec<Obj<2>>, Vec<u8>);
        assert!(neighbours_share_a_line::<Boxes>() && neighbours_share_a_line::<Kept>());
        assert!(neighbours_share_a_line::<ThreadOut>());
        let bare: Vec<Kept> = (0..8).map(|_| (Vec::new(), Vec::new())).collect();
        let (workers, outs) = per_thread(bare, &FRAMES);
        assert!(alone(&workers) && alone(&outs));
        assert_eq!((workers.len(), outs.len()), (8, 8));
        let (workers, outs) =
            per_thread::<Boxes>((0..8).map(|_| Default::default()).collect(), &FRAMES);
        assert!(alone(&workers) && alone(&outs));
    }

    #[test]
    fn every_candidate_runs_its_frames_on_several_threads() {
        let source = vec![1u8; 64];
        let timing = Timing {
            samples: 1,
            rounds: 1,
            sample: Duration::from_millis(1),
            warmup: Duration::from_millis(1),
            clock_step_ns: 41.0,
        };
        for candidate in CANDIDATES {
            let plan = Plan {
                objects: 8,
                slices: vec![16, 64],
                source: &source,
            };
            let mut job = job::<2>(candidate, plan, 3, FRAMES, &timing);
            let mut record = Record::new("B", candidate, json!({}));
            assert!(job(&mut record, 0).is_ok(), "{candidate}");
            let samples = record.to_json()["metrics"]["ns_per_object"]["samples"]
                .as_array()
                .map(Vec::len);
            // Three threads, four frames each.
            assert_eq!(samples, Some(12), "{candidate}");
        }
    }
}
