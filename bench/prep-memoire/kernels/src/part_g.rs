//! Part G: records of a log written by several threads and read by one. One `rtrb` ring per
//! writer, against one `ArrayQueue` shared by every writer, which overwrites its oldest record
//! when full (`force_push`).
//!
//! Each writer writes as fast as it can, first for the warm-up (untimed), then for the window.
//! In the window, the writes are timed by packets of `packet` writes (one pair of clock
//! readings per packet: a write alone lasts less than a few steps of the clock); one packet in
//! `single_every` is timed write by write instead, for the 99th centile of one write, made or
//! refused. A ring that is full refuses the record (lost by the writer, nothing written); the
//! shared queue, full, writes it over its oldest (that one lost, the write made). The reader
//! visits the queues without pause, taking at most what a ring holds at its visit, and, once
//! every writer is done, empties them. Like the writers, it counts from the end of the warm-up:
//! its count and its time start again once every writer has ended its warm-up.
//!
//! A sample is one window: the median of its packets, per write (`write_ns`), and the median of
//! its packets in which no write was refused, per write (`made_write_ns`, the cost of a write
//! that is made, which Q-G1 reads: a refusal of a full ring costs less than a write, and the
//! share of refusals would otherwise weigh on the comparison; a write over the oldest record is
//! made, and counts). The cost of a clock pair is measured apart (`clock_pair`), to be read
//! beside the writes timed alone.

use crate::Timing;
use crate::fields;
use crate::harness::{Histogram, Job, OwnLine, Record, on_threads, own_lines, split};
use bench_runner::ParamsReader;
use bench_runner::whole_nanos;
use crossbeam_queue::ArrayQueue;
use serde_json::json;
use std::hint::{black_box, spin_loop};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A record of the engine's log format: 128 bytes (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.5). A constant of the load, not
/// a setting: the type is sized at compile time.
#[derive(Clone, Copy)]
struct Entry([u64; 16]);

const CANDIDATES: [&str; 2] = [fields::RTRB_RING_PER_WRITER, fields::CROSSBEAM_SHARED_QUEUE];

/// What a lost record is in a form: each form has one way only to lose one, so a push says only
/// whether it lost one, and this, known before the window, says how.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Loss {
    /// Not written: the ring was full (the record is lost, nothing is written).
    Refusal,
    /// Written over the oldest record of the full queue (that one is lost, the write is made).
    Overwrite,
}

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
pub fn cases<'a>(p: &ParamsReader, t: &'a Timing) -> Result<Vec<(Record, Job<'a>)>, String> {
    let window = Window {
        duration: p.millis(fields::G_WINDOW_MS)?,
        warmup: t.warmup,
        per_writer: p.count(fields::G_RECORDS_PER_WRITER)?.max(1),
        packet: p.count(fields::G_PACKET_WRITES)?.max(1),
        single_every: p.count(fields::G_SINGLE_EVERY)?.max(2),
    };
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    for &writers in &p.counts(fields::G_WRITERS)? {
        for candidate in CANDIDATES {
            let params = json!({ "writers": writers });
            let shared = candidate == fields::CROSSBEAM_SHARED_QUEUE;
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
            out.push((Record::new(fields::G, candidate, params), job));
        }
    }
    let clock: Job<'a> = Box::new(move |record, _round| {
        let mut h = Histogram::new();
        let end = Instant::now() + window.duration;
        while Instant::now() < end {
            let start = Instant::now();
            let took = start.elapsed();
            h.add(whole_nanos(took));
        }
        record.histogram("clock_pair_ns", &h);
        record.resolution("clock_pair_ns", t.clock_step_ns);
        Ok(())
    });
    out.push((Record::new(fields::G_CLOCK, fields::STD, json!({})), clock));
    Ok(out)
}

/// What the writers of one window gave.
#[derive(Default)]
struct Written {
    /// Durations of the packets timed together.
    packets: Histogram,
    /// Durations of the packets timed together in which no write was refused.
    made_packets: Histogram,
    /// Writes timed alone, made (over the oldest record or not) or refused.
    made: Histogram,
    refused: Histogram,
    pushes: u64,
    /// Records lost: refused, or written over.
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
        // NaN when the window holds no such packet: a failed reading, never a zero.
        let per_write = |packets: &Histogram| {
            packets
                .quantile(bench_runner::MEDIAN)
                .map_or(f64::NAN, |ns| ns / window.packet as f64)
        };
        for (name, packets) in [
            (fields::WRITE_NS, &w.packets),
            (fields::MADE_WRITE_NS, &w.made_packets),
        ] {
            record.samples(name, "ns", &[per_write(packets)]);
            record.resolution(name, step / window.packet as f64);
        }
        // The share of the window's packets that Q-G1 keeps: those with no refusal.
        record.samples(
            fields::MADE_PACKET_SHARE,
            fields::SHARE,
            &[w.made_packets.total() as f64 / w.packets.total().max(1) as f64],
        );
        record.histogram(fields::MADE_SINGLE_WRITE_NS, &w.made);
        record.resolution(fields::MADE_SINGLE_WRITE_NS, step);
        record.histogram(fields::REFUSED_SINGLE_WRITE_NS, &w.refused);
        record.resolution(fields::REFUSED_SINGLE_WRITE_NS, step);
        record.samples(
            fields::LOST_SHARE,
            fields::SHARE,
            &[w.lost as f64 / w.pushes.max(1) as f64],
        );
        record.samples(
            fields::READER_RECORDS_PER_S,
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
/// lost, and `loss` says what a loss is in this form ([`Loss`]). The end of the warm-up is told
/// to the reader by `warmed`. Both forms are counted by the same steps; in a timed packet, one
/// count of losses, as in the first measure, read by `loss` once the timing is over.
fn write_for(
    window: Window,
    id: usize,
    warmed: &AtomicUsize,
    loss: Loss,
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
                let lost = push(record);
                let took = whole_nanos(start.elapsed());
                if lost && loss == Loss::Refusal {
                    w.refused.add(took);
                } else {
                    w.made.add(took);
                }
                w.lost += u64::from(lost);
                seq += 1;
            }
        } else {
            let mut lost = 0u64;
            let start = Instant::now();
            for _ in 0..window.packet {
                lost += u64::from(push(entry(seq)));
                seq += 1;
            }
            let took = whole_nanos(start.elapsed());
            w.packets.add(took);
            // Only a refusal leaves a packet out: a write over the oldest record is made.
            if lost == 0 || loss == Loss::Overwrite {
                w.made_packets.add(took);
            }
            w.lost += lost;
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

/// The writers that are done, and those whose warm-up is: each on lines of its own, in both
/// forms, so that neither shares a line with the queue, the consumers or the other.
#[derive(Default)]
struct Progress {
    done: OwnLine<AtomicUsize>,
    warmed: OwnLine<AtomicUsize>,
}

/// The ends of one ring per writer: the producers each on lines of their own (a push writes
/// the producer's cached position, `rtrb` 0.4.1), the consumers together, the reader's alone.
type RingEnds = (
    Vec<OwnLine<Mutex<rtrb::Producer<Entry>>>>,
    Vec<rtrb::Consumer<Entry>>,
);

fn ring_ends(writers: usize, per_writer: usize) -> RingEnds {
    let (producers, consumers): (Vec<_>, Vec<_>) = (0..writers)
        .map(|_| rtrb::RingBuffer::<Entry>::new(per_writer))
        .unzip();
    (own_lines(producers.into_iter().map(Mutex::new)), consumers)
}

fn rings(writers: usize, window: Window) -> Result<Outcome, String> {
    let (producers, consumers) = ring_ends(writers, window.per_writer);
    let consumers = Mutex::new(consumers);
    let progress = Progress::default();
    let (done, warmed) = (&*progress.done, &*progress.warmed);
    let results = on_threads(writers + 1, |k, barrier| {
        barrier.wait();
        if k == writers {
            let mut consumers = consumers.lock().unwrap_or_else(PoisonError::into_inner);
            let mut reading = Reading::new(warmed, writers);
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
        // Full, the ring refuses the record.
        let written = write_for(window, k, warmed, Loss::Refusal, |entry| {
            producer.push(entry).is_err()
        });
        done.fetch_add(1, Ordering::Release);
        Side::Writer(written)
    })?;
    Ok(gather(results))
}

fn shared_queue(writers: usize, window: Window) -> Result<Outcome, String> {
    // Its head and its tail are padded by `crossbeam-queue` itself.
    let queue = ArrayQueue::<Entry>::new(window.per_writer * writers);
    let progress = Progress::default();
    let (done, warmed) = (&*progress.done, &*progress.warmed);
    let results = on_threads(writers + 1, |k, barrier| {
        barrier.wait();
        if k == writers {
            let mut reading = Reading::new(warmed, writers);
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
        // Full, the queue writes the record over its oldest.
        let written = write_for(window, k, warmed, Loss::Overwrite, |entry| {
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
                all.made_packets.merge(&w.made_packets);
                all.made.merge(&w.made);
                all.refused.merge(&w.refused);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{LINE_BYTES, alone_on_lines, each_alone};

    fn window() -> Window {
        Window {
            duration: Duration::from_millis(2),
            warmup: Duration::from_millis(1),
            per_writer: 64,
            packet: 4,
            single_every: 2,
        }
    }

    #[test]
    fn no_two_writers_share_a_line() {
        // Bare, three producers with their locks fit in one line: side by side, they would share
        // it, as every push writes the producer's cached position.
        assert!(3 * size_of::<Mutex<rtrb::Producer<Entry>>>() <= LINE_BYTES);
        let (producers, consumers) = ring_ends(12, 8);
        assert_eq!((producers.len(), consumers.len()), (12, 12));
        // Each in its own lines, by its type: aligned to the line, a whole number of lines.
        assert!(each_alone(&producers));
        // The two counters the writers write, in both forms: each alone on its line, one line
        // apart in the struct that holds them.
        assert!(alone_on_lines::<OwnLine<AtomicUsize>>() && alone_on_lines::<Progress>());
        let (done, warmed) = (
            std::mem::offset_of!(Progress, done),
            std::mem::offset_of!(Progress, warmed),
        );
        assert!(done.abs_diff(warmed) >= LINE_BYTES);
        assert_eq!(size_of::<Progress>(), 2 * LINE_BYTES);
    }

    #[test]
    fn the_writes_made_are_timed_by_the_packets_that_refused_none() {
        // Every other packet with one lost record, in each form. No warm-up, no packet timed
        // write by write in the window.
        let w = Window {
            warmup: Duration::ZERO,
            single_every: usize::MAX,
            ..window()
        };
        let run = |loss: Loss| {
            let (mut calls, mut lost) = (0usize, 0u64);
            let written = write_for(w, 0, &AtomicUsize::new(0), loss, |_| {
                let (packet, write) = (calls / w.packet, calls % w.packet);
                calls += 1;
                let dropped = packet % 2 == 1 && write == 0;
                lost += u64::from(dropped);
                dropped
            });
            (written, lost)
        };
        // A ring: a lost record is a refusal, its packet is left out.
        let (refused, lost) = run(Loss::Refusal);
        let all = refused.packets.total();
        let with_a_loss = (0..all).filter(|p| p % 2 == 1).count() as u64;
        assert!(all >= 2, "{all}");
        assert_eq!(refused.made_packets.total(), all - with_a_loss);
        assert_eq!(refused.lost, lost);
        // A queue: a lost record was written over, the write is made, its packet stays.
        let (written, lost) = run(Loss::Overwrite);
        assert_eq!(written.made_packets.total(), written.packets.total());
        assert_eq!(written.lost, lost);
        assert!(written.lost > 0);
        // The ring's window: the sample of Q-G1, the share of packets it keeps, beside every
        // packet's and the single writes'.
        let mut record = Record::new("G", "x", json!({}));
        Outcome {
            written: refused,
            read: 1,
            read_time: Duration::from_millis(1),
        }
        .write(&mut record, w, 41.0);
        let metrics = &record.to_json()["metrics"];
        let kept = (all - with_a_loss) as f64 / all as f64;
        assert_eq!(metrics["made_packet_share"]["samples"], json!([kept]));
        assert!(
            metrics[fields::MADE_WRITE_NS]["samples"][0]
                .as_f64()
                .is_some_and(f64::is_finite)
        );
        assert_eq!(
            metrics[fields::MADE_WRITE_NS]["resolution"],
            json!(41.0 / 4.0)
        );
        for name in [
            "write_ns",
            "made_single_write_ns",
            "refused_single_write_ns",
        ] {
            assert!(metrics.get(name).is_some(), "{name}");
        }
    }

    #[test]
    fn both_forms_write_and_read_a_window() {
        for shared in [false, true] {
            let outcome = if shared {
                shared_queue(2, window())
            } else {
                rings(2, window())
            };
            let w = outcome.as_ref().map(|o| (o.written.pushes, o.read));
            assert!(
                w.is_ok_and(|(pushes, read)| pushes > 0 && read > 0),
                "shared: {shared}"
            );
            // The shared queue never refuses: every packet of it is one of writes made, and
            // none of its single writes is a refusal, whatever it wrote over.
            if let Ok(o) = &outcome
                && shared
            {
                assert_eq!(o.written.made_packets.total(), o.written.packets.total());
                assert_eq!(o.written.refused.total(), 0);
            }
        }
    }
}
