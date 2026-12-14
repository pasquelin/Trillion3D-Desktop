//! Part A: the global allocator of this build, under the loads A1 to A5 (A6 is read at the
//! start of `main`).

use crate::fields::{self, ACTIVE, IDLE, NUDGE, PURGE_ZERO};
use crate::harness::{Job, Record, difference_mib, low_byte, mib, on_threads, sample, split, warm};
use crate::platform::{Kinds, Memory, footprint, kinds, memory};
use crate::{Timing, global};
use bench_runner::ParamsReader;
use crossbeam_queue::ArrayQueue;
use serde_json::{Value, json};
use std::hint::{black_box, spin_loop};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The candidate of part A in this launch: the allocator of the build. In a launch of the mode
/// `purge-zero` (mimalloc told to purge at once), the same allocator is another candidate: its
/// cases pair with those of the default delay, same parameters.
fn candidate(p: &ParamsReader) -> Result<String, String> {
    Ok(if p.flag(fields::PURGE_DELAY_ZERO)? {
        format!("{}{}", global::ALLOCATOR, global::PURGE_ZERO_SUFFIX)
    } else {
        global::ALLOCATOR.to_owned()
    })
}

/// The cases of A1 to A4 that `parts` names, as one group.
pub fn cases<'a>(
    p: &ParamsReader,
    parts: &[String],
    timing: &'a Timing,
) -> Result<Vec<(Record, Job<'a>)>, String> {
    let has = |name: &str| parts.iter().any(|x| x == name);
    let candidate = candidate(p)?;
    let candidate = candidate.as_str();
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    let threads = p.counts(fields::A_THREADS)?;
    // Which launch: the loads of every allocator (`allocators`), or A1 at the threads of the
    // counting builds (`counting`), the same launch in each build Q-E compares.
    let set = p.text(fields::A_SET)?.to_owned();
    if has(fields::A1) {
        for &batch in &p.counts(fields::A1_BATCHES)? {
            for &size in &p.counts(fields::A1_SIZES)? {
                for order in [FreeOrder::Lifo, FreeOrder::Fifo] {
                    for &n in &threads {
                        let params = json!({
                            fields::BATCH: batch, fields::BYTES: size, "free_order": order.name(),
                            fields::SET: set, fields::THREADS: n,
                        });
                        out.push((
                            Record::new(fields::A1, candidate, params),
                            a1(size, batch, order, n, timing),
                        ));
                    }
                }
            }
        }
    }
    if has(fields::A2) {
        let load = CrossLoad {
            capacity: p.count(fields::A2_QUEUE_CAPACITY)?,
            per_sample: p.count(fields::A2_OBJECTS_PER_SAMPLE)?,
            warmup_samples: p.count(fields::A2_WARMUP_SAMPLES)?,
        };
        for &size in &p.counts(fields::A1_SIZES)? {
            for &pairs in &p.counts(fields::A2_PAIRS)? {
                let params = json!({ fields::BYTES: size, fields::PAIRS: pairs, fields::SET: set, fields::THREADS: 2 * pairs });
                out.push((
                    Record::new(fields::A2, candidate, params),
                    a2(size, pairs, load, timing),
                ));
            }
        }
    }
    let cycles = Cycles {
        per_run: p.count(fields::A3_CYCLES)?,
        warmup: p.count(fields::A3_WARMUP_CYCLES)?,
        push_bytes: p.count(fields::A3_PUSH_BYTES)?.max(1),
    };
    for (part, keep) in [(fields::A3, false), (fields::A4, true)] {
        if !has(part) {
            continue;
        }
        let mut targets: Vec<Target> = p
            .counts(fields::A3_TARGETS)?
            .into_iter()
            .map(Target::Grow)
            .collect();
        let alternate = p.counts(fields::A3_ALTERNATE)?;
        if let [a, b] = alternate[..] {
            targets.push(Target::Alternate(a, b));
        } else if !alternate.is_empty() {
            return Err("a3_alternate: two sizes, or none".into());
        }
        for target in targets {
            for &n in &threads {
                let params =
                    json!({ fields::SET: set, fields::TARGET: target.name(), fields::THREADS: n });
                out.push((
                    Record::new(part, candidate, params),
                    a3(target, keep, n, cycles, timing),
                ));
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy)]
enum FreeOrder {
    /// The last allocated is freed first.
    Lifo,
    /// The first allocated is freed first.
    Fifo,
}

impl FreeOrder {
    fn name(self) -> &'static str {
        match self {
            FreeOrder::Lifo => fields::REVERSE,
            FreeOrder::Fifo => fields::SAME,
        }
    }
}

/// A1: on each of `threads` independent threads, batches of `batch` allocations of `size`
/// bytes (each touched by one write), then their release in `order`. A sample is the time of
/// whole batches divided by the pairs.
fn a1<'a>(size: usize, batch: usize, order: FreeOrder, threads: usize, t: &'a Timing) -> Job<'a> {
    Box::new(move |record, round| {
        let samples = split(t.samples, t.rounds, round);
        let per_thread = on_threads(threads, |_, barrier| {
            let mut holder: Vec<Vec<u8>> = Vec::with_capacity(batch);
            let mut out = Vec::with_capacity(samples);
            let mut step = || {
                for i in 0..batch {
                    let mut block = Vec::with_capacity(size);
                    block.push(low_byte(i));
                    holder.push(black_box(block));
                }
                match order {
                    FreeOrder::Lifo => {
                        while let Some(block) = holder.pop() {
                            drop(black_box(block));
                        }
                    }
                    FreeOrder::Fifo => {
                        for block in holder.drain(..) {
                            drop(black_box(block));
                        }
                    }
                }
                batch as u64
            };
            warm(t.warmup, &mut step);
            barrier.wait();
            for _ in 0..samples {
                out.push(sample(t.sample, &mut step));
            }
            out
        })?;
        record.timed_samples(
            fields::NS_PER_PAIR,
            "ns",
            &per_thread.concat(),
            t.clock_step_ns,
        );
        Ok(())
    })
}

#[derive(Clone, Copy)]
struct CrossLoad {
    capacity: usize,
    per_sample: usize,
    warmup_samples: usize,
}

/// A2: `pairs` producers each allocate blocks of `size` bytes (touched) and pass them through a
/// bounded `ArrayQueue` of their own to a consumer thread, which frees them. A sample is the
/// consumer's time to receive and free `per_sample` blocks, divided by them.
fn a2<'a>(size: usize, pairs: usize, load: CrossLoad, t: &'a Timing) -> Job<'a> {
    Box::new(move |record, round| {
        let samples = split(t.samples, t.rounds, round);
        let queues: Vec<ArrayQueue<Vec<u8>>> = (0..pairs)
            .map(|_| ArrayQueue::new(load.capacity.max(1)))
            .collect();
        let per_thread = on_threads(2 * pairs, |k, barrier| {
            let mut out = Vec::with_capacity(samples);
            let producer = k < pairs;
            let queue = &queues[k % pairs];
            for s in 0..load.warmup_samples + samples {
                barrier.wait();
                if producer {
                    for i in 0..load.per_sample {
                        let mut block = Vec::with_capacity(size);
                        block.push(low_byte(i));
                        let mut item = black_box(block);
                        while let Err(back) = queue.push(item) {
                            item = back;
                            spin_loop();
                        }
                    }
                } else {
                    let start = Instant::now();
                    let mut received = 0;
                    while received < load.per_sample {
                        match queue.pop() {
                            Some(block) => {
                                drop(black_box(block));
                                received += 1;
                            }
                            None => spin_loop(),
                        }
                    }
                    if s >= load.warmup_samples {
                        out.push(start.elapsed().as_nanos() as f64 / load.per_sample.max(1) as f64);
                    }
                }
            }
            out
        })?;
        record.samples(fields::NS_PER_PAIR, "ns", &per_thread.concat());
        // A sample is one timing of `per_sample` blocks.
        record.resolution(
            fields::NS_PER_PAIR,
            t.clock_step_ns / load.per_sample.max(1) as f64,
        );
        Ok(())
    })
}

#[derive(Clone, Copy)]
enum Target {
    /// A `Vec<u8>` grown by appends from empty to this many bytes.
    Grow(usize),
    /// One allocation of the first size, then of the second, in turn, each filled.
    Alternate(usize, usize),
}

impl Target {
    fn name(self) -> String {
        match self {
            Target::Grow(n) => format!("grow-{n}"),
            Target::Alternate(a, b) => format!("alternate-{a}-{b}"),
        }
    }

    fn bytes(self, cycle: usize) -> usize {
        match self {
            Target::Grow(n) => n,
            Target::Alternate(a, b) => {
                if cycle.is_multiple_of(2) {
                    a
                } else {
                    b
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Cycles {
    per_run: usize,
    warmup: usize,
    push_bytes: usize,
}

/// Appends `chunk` (cut at the end) to `buffer` until it holds `bytes`.
fn fill(buffer: &mut Vec<u8>, bytes: usize, chunk: &[u8]) {
    while buffer.len() < bytes {
        let take = chunk.len().min(bytes - buffer.len());
        buffer.extend_from_slice(&chunk[..take]);
    }
}

/// A3 (`keep` false) and A4 (`keep` true): on each of `threads` threads, cycles that fill a
/// buffer to the target, then free it (A3) or clear it keeping its capacity (A4). The threads
/// are synchronized at every cycle: once every buffer of a cycle is full, thread 0 reads the
/// footprint between two barriers that no time counts, so that the reading sees every buffer
/// full. A sample is one cycle of one thread, in µs. The footprint at full is written as a
/// growth over thread 0's reading at cycle 0, before the warm-up, between two barriers too, once
/// the threads and their chunk are made and before any buffer of a cycle: in A3, what a full
/// cycle adds; in A4, the capacity kept. The memory kept after the round, over the reading
/// before it.
fn a3<'a>(target: Target, keep: bool, threads: usize, c: Cycles, t: &'a Timing) -> Job<'a> {
    Box::new(move |record, round| {
        let cycles = split(c.per_run, t.rounds, round);
        let before = memory();
        let per_thread = on_threads(threads, |k, barrier| {
            let chunk = vec![1u8; c.push_bytes];
            let mut kept: Vec<u8> = Vec::new();
            let mut times = Vec::with_capacity(cycles);
            let mut full = Vec::with_capacity(if k == 0 { cycles } else { 0 });
            let mut base = None;
            for cycle in 0..c.warmup + cycles {
                if cycle == 0 {
                    barrier.wait();
                    if k == 0 {
                        base = footprint();
                    }
                    barrier.wait();
                }
                let bytes = target.bytes(cycle);
                let start = Instant::now();
                let mut buffer = if keep {
                    std::mem::take(&mut kept)
                } else {
                    match target {
                        Target::Grow(_) => Vec::new(),
                        Target::Alternate(..) => Vec::with_capacity(bytes),
                    }
                };
                fill(&mut buffer, bytes, &chunk);
                black_box(&buffer);
                let filled = start.elapsed();
                let recording = cycle >= c.warmup;
                if recording {
                    barrier.wait();
                    if k == 0 {
                        full.push(difference_mib(footprint(), base));
                    }
                    barrier.wait();
                }
                let release = Instant::now();
                if keep {
                    buffer.clear();
                    kept = buffer;
                } else {
                    drop(buffer);
                }
                let released = release.elapsed();
                if recording {
                    times.push((filled + released).as_secs_f64() * 1e6);
                }
            }
            (times, full)
        })?;
        let after = memory();
        let (times, full): (Vec<_>, Vec<_>) = per_thread.into_iter().unzip();
        record.samples(fields::US_PER_CYCLE, "us", &times.concat());
        record.resolution(fields::US_PER_CYCLE, t.clock_step_ns / 1e3);
        record.samples(fields::FOOTPRINT_GROWTH_AT_FULL, "MiB", &full.concat());
        record.samples(
            fields::FOOTPRINT_KEPT_AFTER_MIB,
            "MiB",
            &[difference_mib(after.footprint, before.footprint)],
        );
        record.samples(
            fields::RESIDENT_KEPT_AFTER_MIB,
            "MiB",
            &[difference_mib(after.resident, before.resident)],
        );
        record
            .note(json!({ "round": round, "before": before.to_json(), "after": after.to_json() }));
        Ok(())
    })
}

/// The modes of A5: what the thread does between the readings, and what it does to have the
/// memory given back besides freeing it (Q-A3 bis).
#[derive(Clone, Copy)]
pub enum Mode {
    /// Sleeps between the readings.
    Idle,
    /// Allocates and frees a small block every `activity`, as a running program would.
    Active,
    /// `Active`, in a process started with the purge delay of mimalloc at zero (the command
    /// gives the variable to this process alone): nothing more is done in it.
    PurgeZero,
    /// `Active`, and `after_ms` after the release, one block of `bytes` is allocated, written
    /// once, and freed: far above the size classes of mimalloc, it takes and gives back pages of
    /// its own, so that a purge whose delay has passed can start.
    Nudge { bytes: usize, after_ms: u64 },
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Idle => IDLE,
            Mode::Active => ACTIVE,
            Mode::PurgeZero => PURGE_ZERO,
            Mode::Nudge { .. } => NUDGE,
        }
    }

    /// Whether the thread keeps allocating a little between the readings.
    fn active(self) -> bool {
        !matches!(self, Mode::Idle)
    }
}

/// A5's settings.
pub struct Release {
    pub bytes: usize,
    pub block: usize,
    pub times_ms: Vec<usize>,
    pub mode: Mode,
    pub activity: Duration,
    pub activity_bytes: usize,
    /// Below this share of the memory freed, what left the footprint while staying resident (G)
    /// is too little for Q-A4 to judge: the command's, from the demand.
    pub moot_share: f64,
    /// The output of the launch: the JSON files of `footprint` are written beside it.
    pub output: PathBuf,
    /// The step of the clock, in ns: the resolution of the nudge's timing.
    pub clock_step_ns: f64,
}

impl Release {
    pub fn read(p: &ParamsReader, output: &Path, clock_step_ns: f64) -> Result<Self, String> {
        let name = p.text(fields::A5_MODE)?;
        let mode = match name {
            IDLE => Mode::Idle,
            ACTIVE => Mode::Active,
            PURGE_ZERO => Mode::PurgeZero,
            NUDGE => Mode::Nudge {
                bytes: p.count(fields::A5_NUDGE_BYTES)?.max(1),
                after_ms: p.whole(fields::A5_NUDGE_DELAY_MS)?,
            },
            other => return Err(format!("a5_mode: unknown '{other}'")),
        };
        // The delay at zero is the mode `purge-zero`, and that mode is the delay at zero.
        let zero = p.flag(fields::PURGE_DELAY_ZERO)?;
        if matches!(mode, Mode::PurgeZero) != zero {
            return Err(format!(
                "a5_mode {name} with purge_delay_zero {zero}: the mode purge-zero, and it \
                 alone, runs with the purge delay at zero"
            ));
        }
        let (bytes, block) = (
            p.count(fields::A5_BYTES)?,
            p.count(fields::A5_BLOCK_BYTES)?.max(1),
        );
        if bytes < block {
            return Err(format!(
                "a5_bytes {bytes} is below a5_block_bytes {block}: A5 allocates whole blocks, \
                 and would allocate nothing"
            ));
        }
        Ok(Self {
            bytes,
            block,
            times_ms: p.counts(fields::A5_TIMES_MS)?,
            mode,
            activity: p.millis(fields::A5_ACTIVITY_MS)?,
            activity_bytes: p.count(fields::A5_ACTIVITY_BYTES)?,
            moot_share: p.number(fields::Q_A4_MOOT_SHARE)?,
            output: output.to_owned(),
            clock_step_ns,
        })
    }

    /// The whole blocks A5 allocates.
    fn blocks(&self) -> usize {
        self.bytes / self.block
    }

    /// The bytes A5 allocates, then frees: whole blocks only, `bytes` cut down to a multiple of
    /// `block` (the command computes the same, `a5_allocated_bytes`). What is given back is
    /// read against this, never against `bytes`.
    fn allocated(&self) -> usize {
        self.blocks() * self.block
    }

    /// The parameters of the case: its mode, and the nudge's size and delay in the mode
    /// `nudge`.
    fn params(&self) -> Value {
        match self.mode {
            Mode::Nudge { bytes, after_ms } => json!({
                fields::MODE: NUDGE,
                "nudge_bytes": bytes,
                "nudge_delay_ms": after_ms,
            }),
            mode => json!({ fields::MODE: mode.name() }),
        }
    }

    /// The totals of the process by kind (`footprint`), its JSON kept beside the output under
    /// `when`.
    fn kinds(&self, when: &str) -> Result<Kinds, String> {
        kinds(&self.output.with_extension(format!("footprint-{when}.json")))
    }
}

/// The nudge of the mode `nudge`: one block of `bytes` allocated, written once (not filled),
/// and freed. When it began after the release, and how long it took: the purge its freeing sets
/// off, if any, is in that time (mimalloc purges during its calls).
fn nudge(bytes: usize, freed_at: Instant) -> (Duration, Duration) {
    let start = Instant::now();
    let mut block: Vec<u8> = Vec::with_capacity(bytes);
    block.push(1);
    drop(black_box(block));
    (start.duration_since(freed_at), start.elapsed())
}

/// Whether the nudge due `when` goes `now`, before the reading due `due`: once its hour has
/// passed, unless that reading was due before it. Late (the thread held up past that reading),
/// the reading due first is still taken first, as on time; at the same instant, the nudge first.
fn nudge_goes(when: Instant, now: Instant, due: Instant) -> bool {
    now >= when && when <= due
}

/// A5: allocates `bytes` in blocks of `block` bytes, each filled, frees them all, then reads the
/// footprint and the resident size at each of `times_ms` after the release. Idle, the thread
/// sleeps between the readings; active, it allocates and frees a small block every `activity`,
/// as a running program would. In the mode `nudge`, the nudge is made once its delay after the
/// release has passed, before the reading due then if one is. The totals of the process by kind
/// (Q-A4: what the system holds reclaimable) are read by `footprint` before the allocation, and
/// at the last instant once its readings are made: neither falls in a timing nor between two
/// readings.
pub fn a5(r: &Release) -> Record {
    let mut record = Record::new(fields::A5, global::ALLOCATOR, r.params());
    // Before `before`: what running `footprint` leaves in this process is in every reading.
    let kinds_before = r.kinds("before-allocation");
    let before = memory();
    let count = r.blocks();
    let mut blocks: Vec<Vec<u8>> = Vec::with_capacity(count);
    for _ in 0..count {
        blocks.push(vec![1u8; r.block]);
    }
    black_box(&blocks);
    let peak = memory();
    let start = Instant::now();
    blocks.clear();
    let freed_in = start.elapsed();
    let freed_at = Instant::now();
    // The nudge still to make: its size and when it is due.
    let mut pending = match r.mode {
        Mode::Nudge { bytes, after_ms } => {
            Some((bytes, freed_at + Duration::from_millis(after_ms)))
        }
        Mode::Idle | Mode::Active | Mode::PurgeZero => None,
    };
    let mut nudged: Option<(Duration, Duration)> = None;
    let mut series = Vec::with_capacity(r.times_ms.len());
    for &ms in &r.times_ms {
        let due = freed_at + Duration::from_millis(ms as u64);
        loop {
            let now = Instant::now();
            if let Some((bytes, when)) = pending
                && nudge_goes(when, now, due)
            {
                nudged = Some(nudge(bytes, freed_at));
                pending = None;
                continue;
            }
            if now >= due {
                break;
            }
            // Wake for the reading, or for the nudge if it comes first.
            let until = pending.map_or(due, |(_, when)| when.min(due));
            if r.mode.active() {
                let mut small = Vec::with_capacity(r.activity_bytes.max(1));
                small.push(1u8);
                drop(black_box(small));
                std::thread::sleep(
                    r.activity
                        .min(until.saturating_duration_since(Instant::now())),
                );
            } else {
                std::thread::sleep(until.saturating_duration_since(Instant::now()));
            }
        }
        let read_at = freed_at.elapsed();
        let now = memory();
        series.push((ms, read_at, now));
    }
    if let Mode::Nudge { .. } = r.mode {
        // NaN when the nudge was due after the last reading (the command refuses that).
        let (at, took) = nudged.map_or((f64::NAN, f64::NAN), |(at, took)| {
            (at.as_secs_f64() * 1e3, took.as_secs_f64() * 1e6)
        });
        record.samples(fields::NUDGE_AT_MS, "ms", &[at]);
        record.samples("nudge_us", "us", &[took]);
        record.resolution("nudge_us", r.clock_step_ns / 1e3);
    }
    // The last instant: the one Q-A4 reads.
    let last = r.times_ms.last().copied().unwrap_or(0);
    let kinds_from = freed_at.elapsed();
    let kinds_after = r.kinds(&format!("at-{last}ms"));
    let kinds_to = freed_at.elapsed();
    let share = |peak: Option<u64>, base: Option<u64>, now: Option<u64>| -> f64 {
        match (peak, base, now) {
            (Some(p), Some(b), Some(n)) if p > b => (p as f64 - n as f64) / (p - b) as f64,
            _ => f64::NAN,
        }
    };
    let mut readings = Vec::new();
    for (ms, read_at, now) in &series {
        let returned_footprint = share(peak.footprint, before.footprint, now.footprint);
        let returned_resident = share(peak.resident, before.resident, now.resident);
        record.samples(
            &format!("returned_mib_footprint_at_{ms}ms"),
            "MiB",
            &[difference_mib(peak.footprint, now.footprint)],
        );
        record.samples(
            &format!("returned_mib_resident_at_{ms}ms"),
            "MiB",
            &[difference_mib(peak.resident, now.resident)],
        );
        record.samples(
            &format!("returned_share_footprint_at_{ms}ms"),
            fields::SHARE,
            &[returned_footprint],
        );
        record.samples(
            &format!("returned_share_resident_at_{ms}ms"),
            fields::SHARE,
            &[returned_resident],
        );
        readings.push(json!({
            "due_ms": ms,
            "read_at_ms": read_at.as_secs_f64() * 1e3,
            "memory": now.to_json(),
        }));
    }
    record.samples("release_ms", "ms", &[freed_in.as_secs_f64() * 1e3]);
    let (gain_share, moot_because) =
        reusable_share(r, &peak, series.last(), &kinds_before, &kinds_after);
    record.samples(
        &fields::reclaimable_gain_share(last),
        fields::SHARE,
        &[gain_share],
    );
    for (when, reading) in [
        ("before_allocation".to_owned(), &kinds_before),
        (format!("at_{last}ms"), &kinds_after),
    ] {
        let figures = reading.as_ref().map_or([f64::NAN; 4], |k| {
            [k.reclaimable, k.dirty, k.swapped, k.footprint].map(mib)
        });
        let names = ["reclaimable", "dirty", "swapped", "footprint_by_tool"];
        for (name, figure) in names.into_iter().zip(figures) {
            record.samples(&format!("{name}_{when}_mib"), "MiB", &[figure]);
        }
        // The tool's total footprint less the `phys_footprint` it reads: zero when they agree.
        let gap = reading.as_ref().ok().and_then(|k| {
            k.phys_footprint
                .map(|phys| k.footprint as f64 - phys as f64)
        });
        record.samples(
            &format!("footprint_by_tool_less_phys_footprint_{when}_bytes"),
            fields::BYTES,
            &[gap.unwrap_or(f64::NAN)],
        );
    }
    let why = |reading: &Result<Kinds, String>| reading.as_ref().err().cloned();
    record.note(json!({
        fields::ALLOCATED_BYTES: r.allocated(),
        "blocks": count,
        "before": before.to_json(),
        "peak": peak.to_json(),
        "footprint_tool": {
            "command": "/usr/bin/footprint --pid <pid> -f bytes -w --json <output>.footprint-<when>.json",
            "before_allocation_failed_because": why(&kinds_before),
            "at_last_instant_failed_because": why(&kinds_after),
            "at_last_instant_read_from_ms": kinds_from.as_secs_f64() * 1e3,
            "at_last_instant_read_to_ms": kinds_to.as_secs_f64() * 1e3,
            "gain_share_null_because": moot_because,
        },
        "after_release": readings,
        "allocator_statistics": global::mimalloc_stats().unwrap_or(Value::Null),
    }));
    record
}

/// Q-A4 in one process: the rise of the reclaimable memory between the two readings of
/// `footprint`, over G, what left the footprint while staying resident at the last instant
/// (the footprint given back less the resident size given back); NaN, with the reason, when a
/// reading failed or when G is under `moot_share` of the memory freed.
fn reusable_share(
    r: &Release,
    peak: &Memory,
    last: Option<&(usize, Duration, Memory)>,
    before: &Result<Kinds, String>,
    after: &Result<Kinds, String>,
) -> (f64, Option<String>) {
    let Some((_, _, now)) = last else {
        return (f64::NAN, Some("no reading after the release".into()));
    };
    let g =
        difference_mib(peak.footprint, now.footprint) - difference_mib(peak.resident, now.resident);
    let freed = mib(r.allocated() as u64);
    let (Ok(before), Ok(after)) = (before, after) else {
        return (f64::NAN, Some("a reading of footprint failed".into()));
    };
    if g.is_nan() {
        return (
            f64::NAN,
            Some("a reading of the footprint or the resident size failed".into()),
        );
    }
    if g < r.moot_share * freed {
        return (
            f64::NAN,
            Some(format!(
                "G ({g} MiB) is under {} of the memory freed ({freed} MiB): nothing reusable to judge",
                r.moot_share
            )),
        );
    }
    ((mib(after.reclaimable) - mib(before.reclaimable)) / g, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(mode: &str, zero: bool) -> Result<Release, String> {
        release_of(mode, zero, 1024, 64, 0.1)
    }

    fn release_of(
        mode: &str,
        zero: bool,
        bytes: u64,
        block: u64,
        moot: f64,
    ) -> Result<Release, String> {
        let values = json!({
            "a5_mode": mode, "purge_delay_zero": zero, "a5_bytes": bytes, "a5_block_bytes": block,
            "a5_times_ms": [0, 10], "a5_activity_ms": 1, "a5_activity_bytes": 64,
            "a5_nudge_bytes": 4096, "a5_nudge_delay_ms": 5, "q_a4_moot_share": moot,
        });
        Release::read(&ParamsReader::new(&values), Path::new("out.json"), 41.0)
    }

    #[test]
    fn what_a5_gives_back_is_read_against_its_whole_blocks() {
        // 100 000 bytes in blocks of 64 KiB: one block, 65 536 bytes, not the 100 000 asked.
        let r = release_of("active", false, 100_000, 65_536, 0.6);
        assert!(
            r.as_ref()
                .is_ok_and(|r| r.blocks() == 1 && r.allocated() == 65_536)
        );
        assert!(release_of("active", false, 65_535, 65_536, 0.6).is_err());
        let Ok(r) = r else { return };
        // G of 45 000 bytes: above 0.6 of what was allocated (39 322 bytes), below 0.6 of the
        // 100 000 bytes asked (60 000). Read against the blocks, the share is computed.
        let peak = Memory {
            footprint: Some(10 << 20),
            resident: Some(10 << 20),
            lifetime_peak_footprint: None,
        };
        let now = Memory {
            footprint: Some((10 << 20) - 45_000),
            ..peak
        };
        let kinds = |reclaimable| {
            Ok(Kinds {
                reclaimable,
                dirty: 0,
                swapped: 0,
                footprint: 0,
                phys_footprint: None,
            })
        };
        let last = (10, Duration::ZERO, now);
        let (share, moot) = reusable_share(&r, &peak, Some(&last), &kinds(0), &kinds(45_000));
        assert_eq!(moot, None);
        assert!((share - 1.0).abs() < 1e-9, "{share}");
    }

    #[test]
    fn the_modes_of_a5_and_the_purge_delay_go_together() {
        for (mode, zero, active) in [
            ("idle", false, false),
            ("active", false, true),
            ("purge-zero", true, true),
            ("nudge", false, true),
        ] {
            let r = release(mode, zero);
            assert!(r.as_ref().is_ok_and(|r| r.mode.name() == mode), "{mode}");
            assert!(r.is_ok_and(|r| r.mode.active() == active), "{mode}");
        }
        // The delay at zero is the mode purge-zero, and that mode is the delay at zero.
        assert!(release("purge-zero", false).is_err());
        assert!(release("active", true).is_err());
        assert!(release("collect", false).is_err());
        let nudge = release("nudge", false).ok().map(|r| r.params());
        assert_eq!(
            nudge,
            Some(json!({ "mode": "nudge", "nudge_bytes": 4096, "nudge_delay_ms": 5 }))
        );
    }

    #[test]
    fn the_nudge_never_goes_before_a_reading_due_before_it() {
        let base = Instant::now();
        let ms = |n: u64| base + Duration::from_millis(n);
        // Due at 1 100 ms; the reading of 1 000 ms first, even when the thread wakes late.
        assert!(!nudge_goes(ms(1100), ms(1200), ms(1000)));
        // Its hour passed, before the reading of 1 500 ms.
        assert!(nudge_goes(ms(1100), ms(1200), ms(1500)));
        // Its hour not come.
        assert!(!nudge_goes(ms(1100), ms(1050), ms(1500)));
        // Due with a reading: the nudge first.
        assert!(nudge_goes(ms(1000), ms(1000), ms(1000)));
    }

    #[test]
    fn a_nudge_says_when_it_began_and_how_long_it_took() {
        let freed_at = Instant::now();
        let (at, took) = nudge(1 << 20, freed_at);
        assert!(at <= freed_at.elapsed());
        assert!(took < Duration::from_secs(1));
    }
}
