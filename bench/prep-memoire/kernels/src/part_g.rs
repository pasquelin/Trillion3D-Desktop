//! Part G: records of a log written by several threads and read by one. One `rtrb` ring per
//! writer, against one `ArrayQueue` shared by every writer, which overwrites its oldest record
//! when full (`force_push`).
//!
//! Each writer writes as fast as it can, first for the warm-up (untimed), then for the window.
//! In the window, the writes are timed by packets of `packet` writes (one pair of clock
//! readings per packet: a write alone lasts less than a few steps of the clock); one packet in
//! `single_every` is timed write by write instead, for the 99th centile of one write, accepted
//! or lost. A ring that is full refuses the record (lost by the writer); the shared queue,
//! full, drops its oldest (lost too). The reader visits the queues without pause, taking at
//! most what a ring holds at its visit, and, once every writer is done, empties them. Like the
//! writers, it counts from the end of the warm-up: its count and its time start again once
//! every writer has ended its warm-up.
//!
//! A sample is one window: the median of its packets, per write. The cost of a clock pair is
//! measured apart (`clock_pair`), to be read beside the writes timed alone.

use crate::Timing;
use crate::harness::{Histogram, Job, Params, Record, on_threads, split};
use crossbeam_queue::ArrayQueue;
use serde_json::json;
use std::hint::{black_box, spin_loop};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A record of the engine's log format: 128 bytes (`core.md` §3.5). A constant of the load, not
/// a setting: the type is sized at compile time.
#[derive(Clone, Copy)]
struct Entry([u64; 16]);

const CANDIDATES: [&str; 2] = ["rtrb-ring-per-writer", "crossbeam-shared-queue"];

#[derive(Clone, Copy)]
struct Window {
    duration: Duration,
    warmup: Duration,
    /// Records each writer's ring holds; the shared queue holds as many per writer.
    per_writer: usize,
    /// Writes timed together.
    packet: usize,
    /// One packet in this many is timed write by write.
    single_every: usize,
}

/// The cases of part G, as one group, and the cost of the clock around one write.
pub fn cases<'a>(p: &Params, t: &'a Timing) -> Result<Vec<(Record, Job<'a>)>, String> {
    let window = Window {
        duration: p.millis("g_window_ms")?,
        warmup: t.warmup,
        per_writer: p.size("g_records_per_writer")?.max(1),
        packet: p.size("g_packet_writes")?.max(1),
        single_every: p.size("g_single_every")?.max(2),
    };
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    for &writers in &p.sizes("g_writers")? {
        for candidate in CANDIDATES {
            let params = json!({ "writers": writers });
            let shared = candidate == "crossbeam-shared-queue";
            let job: Job<'a> = Box::new(move |record, round| {
                let writers = writers.max(1);
                for _ in 0..split(t.samples, t.rounds, round) {
                    let w = if shared {
                        shared_queue(writers, window)?
                    } else {
                        rings(writers, window)?
                    };
                    w.write(record, window, t.clock_step_ns);
                }
                Ok(())
            });
            out.push((Record::new("G", candidate, params), job));
        }
    }
    let clock: Job<'a> = Box::new(move |record, _round| {
        let mut h = Histogram::new();
        let end = Instant::now() + window.duration;
        while Instant::now() < end {
            let start = Instant::now();
            let took = start.elapsed();
            h.add(took.as_nanos() as u64);
        }
        record.histogram("clock_pair_ns", &h);
        record.resolution("clock_pair_ns", t.clock_step_ns);
        Ok(())
    });
    out.push((Record::new("G-clock", "std", json!({})), clock));
    Ok(out)
}

/// What the writers of one window gave.
#[derive(Default)]
struct Written {
    /// Durations of the packets timed together.
    packets: Histogram,
    /// Writes timed alone, accepted or lost.
    accepted: Histogram,
    lost_writes: Histogram,
    pushes: u64,
    lost: u64,
}

/// What one window gave.
#[derive(Default)]
struct Outcome {
    written: Written,
    read: u64,
    read_time: Duration,
}

impl Outcome {
    fn write(self, record: &mut Record, window: Window, step: f64) {
        let w = &self.written;
        let per_write = w
            .packets
            .quantile(0.5)
            .map_or(f64::NAN, |ns| ns / window.packet as f64);
        record.samples("write_ns", "ns", &[per_write]);
        record.resolution("write_ns", step / window.packet as f64);
        record.histogram("accepted_write_ns", &w.accepted);
        record.resolution("accepted_write_ns", step);
        record.histogram("lost_write_ns", &w.lost_writes);
        record.resolution("lost_write_ns", step);
        record.samples(
            "lost_share",
            "share",
            &[w.lost as f64 / w.pushes.max(1) as f64],
        );
        record.samples(
            "reader_records_per_s",
            "records/s",
            &[self.read as f64 / self.read_time.as_secs_f64().max(f64::MIN_POSITIVE)],
        );
        record.note(json!({
            "writes": w.pushes,
            "lost": w.lost,
            "read": self.read,
            "packet_writes": window.packet,
            "single_every": window.single_every,
        }));
    }
}

/// Writes for the warm-up, untimed, then for the window: `push` returns whether a record was
/// lost (the one refused, or the oldest dropped). The end of the warm-up is told to the reader
/// by `warmed`.
fn write_for(
    window: Window,
    id: usize,
    warmed: &AtomicUsize,
    mut push: impl FnMut(Entry) -> bool,
) -> Written {
    let mut w = Written::default();
    let mut seq = 0u64;
    let entry = |seq: u64| {
        let mut entry = Entry([seq; 16]);
        entry.0[0] = id as u64;
        black_box(entry)
    };
    let warm_end = Instant::now() + window.warmup;
    while Instant::now() < warm_end {
        for _ in 0..window.packet {
            black_box(push(entry(seq)));
            seq += 1;
        }
    }
    warmed.fetch_add(1, Ordering::Release);
    let end = Instant::now() + window.duration;
    for packet in 0.. {
        if packet % window.single_every == window.single_every - 1 {
            for _ in 0..window.packet {
                let record = entry(seq);
                let start = Instant::now();
                let dropped = push(record);
                let took = start.elapsed().as_nanos() as u64;
                if dropped {
                    w.lost_writes.add(took);
                } else {
                    w.accepted.add(took);
                }
                w.lost += u64::from(dropped);
                seq += 1;
            }
        } else {
            let mut dropped = 0u64;
            let start = Instant::now();
            for _ in 0..window.packet {
                dropped += u64::from(push(entry(seq)));
                seq += 1;
            }
            w.packets.add(start.elapsed().as_nanos() as u64);
            w.lost += dropped;
        }
        w.pushes += window.packet as u64;
        if Instant::now() >= end {
            break;
        }
    }
    w
}

/// What a thread of a window gives: a writer's writes, or the reader's count and time.
enum Side {
    Writer(Written),
    Reader(u64, Duration),
}

/// The reader's count and time, started again once every writer has ended its warm-up, so
/// that they cover what the writers count.
struct Reading<'a> {
    warmed: &'a AtomicUsize,
    writers: usize,
    start: Instant,
    read: u64,
    counting: bool,
}

impl<'a> Reading<'a> {
    fn new(warmed: &'a AtomicUsize, writers: usize) -> Self {
        Self {
            warmed,
            writers,
            start: Instant::now(),
            read: 0,
            counting: false,
        }
    }

    /// Starts the count again at the end of the warm-up of every writer, once.
    fn at_visit(&mut self) {
        if !self.counting && self.warmed.load(Ordering::Acquire) == self.writers {
            self.counting = true;
            self.read = 0;
            self.start = Instant::now();
        }
    }

    fn done(self) -> Side {
        Side::Reader(self.read, self.start.elapsed())
    }
}

fn rings(writers: usize, window: Window) -> Result<Outcome, String> {
    let (producers, consumers): (Vec<_>, Vec<_>) = (0..writers)
        .map(|_| rtrb::RingBuffer::<Entry>::new(window.per_writer))
        .unzip();
    let producers: Vec<_> = producers.into_iter().map(Mutex::new).collect();
    let consumers = Mutex::new(consumers);
    let (done, warmed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let results = on_threads(writers + 1, |k, barrier| {
        barrier.wait();
        if k == writers {
            let mut consumers = consumers.lock().unwrap_or_else(PoisonError::into_inner);
            let mut reading = Reading::new(&warmed, writers);
            let mut sum = 0u64;
            loop {
                reading.at_visit();
                let finished = done.load(Ordering::Acquire) == writers;
                let mut any = false;
                for c in consumers.iter_mut() {
                    // At most what the ring holds now: the next ring waits no longer than that.
                    for _ in 0..c.slots() {
                        let Ok(entry) = c.pop() else { break };
                        sum = sum.wrapping_add(entry.0[1]);
                        reading.read += 1;
                        any = true;
                    }
                }
                if finished && !any {
                    break;
                }
                if !any {
                    spin_loop();
                }
            }
            black_box(sum);
            return reading.done();
        }
        let mut producer = producers[k].lock().unwrap_or_else(PoisonError::into_inner);
        let written = write_for(window, k, &warmed, |entry| producer.push(entry).is_err());
        done.fetch_add(1, Ordering::Release);
        Side::Writer(written)
    })?;
    Ok(gather(results))
}

fn shared_queue(writers: usize, window: Window) -> Result<Outcome, String> {
    let queue = ArrayQueue::<Entry>::new(window.per_writer * writers);
    let (done, warmed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let results = on_threads(writers + 1, |k, barrier| {
        barrier.wait();
        if k == writers {
            let mut reading = Reading::new(&warmed, writers);
            let mut sum = 0u64;
            loop {
                reading.at_visit();
                let finished = done.load(Ordering::Acquire) == writers;
                let mut any = false;
                while let Some(entry) = queue.pop() {
                    // The queue may never be empty while the writers write: checked here too.
                    reading.at_visit();
                    sum = sum.wrapping_add(entry.0[1]);
                    reading.read += 1;
                    any = true;
                }
                if finished && !any {
                    break;
                }
                if !any {
                    spin_loop();
                }
            }
            black_box(sum);
            return reading.done();
        }
        let written = write_for(window, k, &warmed, |entry| {
            queue.force_push(entry).is_some()
        });
        done.fetch_add(1, Ordering::Release);
        Side::Writer(written)
    })?;
    Ok(gather(results))
}

fn gather(results: Vec<Side>) -> Outcome {
    let mut outcome = Outcome::default();
    for side in results {
        match side {
            Side::Writer(w) => {
                let all = &mut outcome.written;
                all.packets.merge(&w.packets);
                all.accepted.merge(&w.accepted);
                all.lost_writes.merge(&w.lost_writes);
                all.pushes += w.pushes;
                all.lost += w.lost;
            }
            Side::Reader(read, time) => {
                outcome.read += read;
                outcome.read_time = outcome.read_time.max(time);
            }
        }
    }
    outcome
}
