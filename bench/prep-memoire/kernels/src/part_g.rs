//! Part G: records of a log written by several threads and read by one. One `rtrb` ring per
//! writer, against one `ArrayQueue` shared by every writer, which overwrites its oldest record
//! when full (`force_push`).
//!
//! Each writer writes as fast as it can for the window; each write is timed alone (two clock
//! readings around it, whose own cost is measured apart: `clock_pair`). A ring that is full
//! refuses the record (lost by the writer); the shared queue, full, drops its oldest (lost
//! too). The reader visits the queues without pause and, once every writer is done, empties
//! them.

use crate::harness::{Histogram, Job, Params, Record, on_threads};
use crossbeam_queue::ArrayQueue;
use serde_json::json;
use std::hint::{black_box, spin_loop};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// A record of the engine's log format: 128 bytes (`core.md` §3.5). A constant of the load, not
/// a setting: the type is sized at compile time.
#[derive(Clone, Copy)]
struct Entry([u64; 16]);

const CANDIDATES: [&str; 2] = ["rtrb-ring-per-writer", "crossbeam-shared-queue"];

#[derive(Clone, Copy)]
struct Window {
    duration: Duration,
    /// Records each writer's ring holds; the shared queue holds as many per writer.
    per_writer: usize,
}

/// The cases of part G, as one group, and the cost of the clock around one write.
pub fn cases(p: &Params) -> Result<Vec<(Record, Job<'static>)>, String> {
    let window = Window {
        duration: p.millis("g_window_ms")?,
        per_writer: p.size("g_records_per_writer")?.max(1),
    };
    let mut out: Vec<(Record, Job<'static>)> = Vec::new();
    for &writers in &p.sizes("g_writers")? {
        for candidate in CANDIDATES {
            let params = json!({ "writers": writers });
            let shared = candidate == "crossbeam-shared-queue";
            let job: Job<'static> = Box::new(move |record, _round| {
                let w = if shared {
                    shared_queue(writers.max(1), window)?
                } else {
                    rings(writers.max(1), window)?
                };
                w.write(record);
                Ok(())
            });
            out.push((Record::new("G", candidate, params), job));
        }
    }
    let clock: Job<'static> = Box::new(move |record, _round| {
        let mut h = Histogram::new();
        let end = Instant::now() + window.duration;
        while Instant::now() < end {
            let start = Instant::now();
            let took = start.elapsed();
            h.add(took.as_nanos() as u64);
        }
        record.histogram("clock_pair_ns", &h);
        Ok(())
    });
    out.push((Record::new("G-clock", "std", json!({})), clock));
    Ok(out)
}

/// What one window gave.
struct Outcome {
    writes: Histogram,
    pushes: u64,
    lost: u64,
    read: u64,
    read_time: Duration,
}

impl Outcome {
    fn write(self, record: &mut Record) {
        record.histogram("write_ns", &self.writes);
        record.samples(
            "lost_share",
            "share",
            &[self.lost as f64 / self.pushes.max(1) as f64],
        );
        record.samples(
            "reader_records_per_s",
            "records/s",
            &[self.read as f64 / self.read_time.as_secs_f64().max(f64::MIN_POSITIVE)],
        );
        record.note(json!({ "writes": self.pushes, "lost": self.lost, "read": self.read }));
    }
}

/// Writes for the window: `push` returns whether a record was lost (the one refused, or the
/// oldest dropped). The histogram of the writes, their number, the records lost.
fn write_for(
    window: Window,
    id: usize,
    mut push: impl FnMut(Entry) -> bool,
) -> (Histogram, u64, u64) {
    let mut h = Histogram::new();
    let (mut pushes, mut lost) = (0u64, 0u64);
    let end = Instant::now() + window.duration;
    let mut seq = 0u64;
    loop {
        let mut entry = Entry([seq; 16]);
        entry.0[0] = id as u64;
        let start = Instant::now();
        let dropped = push(black_box(entry));
        let now = Instant::now();
        h.add((now - start).as_nanos() as u64);
        pushes += 1;
        lost += u64::from(dropped);
        seq += 1;
        if now >= end {
            break;
        }
    }
    (h, pushes, lost)
}

fn rings(writers: usize, window: Window) -> Result<Outcome, String> {
    let (producers, consumers): (Vec<_>, Vec<_>) = (0..writers)
        .map(|_| rtrb::RingBuffer::<Entry>::new(window.per_writer))
        .unzip();
    let producers: Vec<_> = producers.into_iter().map(std::sync::Mutex::new).collect();
    let consumers = std::sync::Mutex::new(consumers);
    let done = AtomicUsize::new(0);
    let results = on_threads(writers + 1, |k, barrier| {
        barrier.wait();
        if k == writers {
            let mut consumers = consumers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let start = Instant::now();
            let mut read = 0u64;
            let mut sum = 0u64;
            loop {
                let finished = done.load(Ordering::Acquire) == writers;
                let mut any = false;
                for c in consumers.iter_mut() {
                    while let Ok(entry) = c.pop() {
                        sum = sum.wrapping_add(entry.0[1]);
                        read += 1;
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
            return (Histogram::new(), 0, 0, read, start.elapsed());
        }
        let mut producer = producers[k]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (h, pushes, lost) = write_for(window, k, |entry| producer.push(entry).is_err());
        done.fetch_add(1, Ordering::Release);
        (h, pushes, lost, 0, Duration::ZERO)
    })?;
    Ok(gather(results))
}

fn shared_queue(writers: usize, window: Window) -> Result<Outcome, String> {
    let queue = ArrayQueue::<Entry>::new(window.per_writer * writers);
    let done = AtomicUsize::new(0);
    let results = on_threads(writers + 1, |k, barrier| {
        barrier.wait();
        if k == writers {
            let start = Instant::now();
            let mut read = 0u64;
            let mut sum = 0u64;
            loop {
                let finished = done.load(Ordering::Acquire) == writers;
                let mut any = false;
                while let Some(entry) = queue.pop() {
                    sum = sum.wrapping_add(entry.0[1]);
                    read += 1;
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
            return (Histogram::new(), 0, 0, read, start.elapsed());
        }
        let (h, pushes, lost) = write_for(window, k, |entry| queue.force_push(entry).is_some());
        done.fetch_add(1, Ordering::Release);
        (h, pushes, lost, 0, Duration::ZERO)
    })?;
    Ok(gather(results))
}

fn gather(results: Vec<(Histogram, u64, u64, u64, Duration)>) -> Outcome {
    let mut outcome = Outcome {
        writes: Histogram::new(),
        pushes: 0,
        lost: 0,
        read: 0,
        read_time: Duration::ZERO,
    };
    for (h, pushes, lost, read, time) in results {
        outcome.writes.merge(&h);
        outcome.pushes += pushes;
        outcome.lost += lost;
        outcome.read += read;
        outcome.read_time = outcome.read_time.max(time);
    }
    outcome
}
