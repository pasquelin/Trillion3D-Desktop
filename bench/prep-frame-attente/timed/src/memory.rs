//! Part D: the memory throughput of the processor, on the two passes the design sizes in
//! bytes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! §3.9). Plain arithmetic of the standard library, no logic of the engine.
//!
//! - D1: read two state arrays in structure-of-arrays form (previous and last: positions in
//!   `f64`, rotations and scales in `f32`, 52 bytes per entity each), write a third (40 bytes:
//!   the position in `f32`, the rotation, the scale), by interpolating between the two.
//! - D2: read 56 bytes per entity (the same state, and a 4-byte index), write one record of 64
//!   bytes aligned on 16 per entity (index, flags, the position split in a high and a low
//!   `f32` part, rotation, scale, padding) into preallocated buffers.
//!
//! On `t` threads, the entities are split into `t` disjoint ranges, one per thread, in
//! `std::thread::scope`. The threads live for a whole run: between two passes they spin on a
//! counter, no lock; the main thread takes the first range and times each sample from the
//! release of its first pass to the end of the last range of its last pass.

use crate::Line;
use crate::fields;
use crate::stats;
use bench_runner::NANOS_PER_SECOND;
use bench_runner::whole_nanos;
use bench_runner::{Gap, ParamsReader, SplitMix64};
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The state of an entity, in columns: 24 + 16 + 12 = 52 bytes per entity.
struct States {
    position: [Vec<f64>; 3],
    rotation: [Vec<f32>; 4],
    scale: [Vec<f32>; 3],
}

/// D2's input: a state and an index, 56 bytes per entity.
struct Source {
    state: States,
    index: Vec<u32>,
}

/// One record of D2: 64 bytes, aligned on 16.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Record {
    index: u32,
    flags: u32,
    high: [f32; 3],
    low: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    reserve: u32,
}

// The constants of the load of part D, fixed by the commit like the bounds of the draws of
// `prep-maths`, and written in the result (`constants`):
/// Positions are drawn within ±this many metres: a world of 20 km, where an `f32` alone loses
/// the millimetre and D2's split into a high and a low part matters.
const POSITION_HALF_RANGE_M: f64 = 10_000.0;
/// Scales are drawn in this range: shrunk and grown objects, none flat.
const SCALE_RANGE: (f64, f64) = (0.5, 2.0);
/// Where D1 interpolates between the two states: neither end (no shortcut on either state),
/// and a fraction exact in binary, the same at every pass.
const INTERPOLATION_T: f32 = 0.375;

const STATE_BYTES: u64 = 52;
const OUTPUT_BYTES: u64 = 40;
const SOURCE_BYTES: u64 = 56;
const RECORD_BYTES: u64 = 64;

impl States {
    /// `n` states drawn from `rng`: positions within ±`POSITION_HALF_RANGE_M`, unit rotations,
    /// scales in `SCALE_RANGE`.
    fn drawn(n: usize, rng: &mut SplitMix64) -> Self {
        let mut s = States {
            position: std::array::from_fn(|_| Vec::with_capacity(n)),
            rotation: std::array::from_fn(|_| Vec::with_capacity(n)),
            scale: std::array::from_fn(|_| Vec::with_capacity(n)),
        };
        for _ in 0..n {
            for column in &mut s.position {
                column.push((2.0 * rng.unit() - 1.0) * POSITION_HALF_RANGE_M);
            }
            let q: [f64; 4] = std::array::from_fn(|_| rng.unit() - 0.5);
            let length = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-6);
            for (column, x) in s.rotation.iter_mut().zip(q) {
                column.push((x / length) as f32);
            }
            for column in &mut s.scale {
                let (low, high) = SCALE_RANGE;
                column.push((low + (high - low) * rng.unit()) as f32);
            }
        }
        s
    }
}

/// D1's output in columns, one range of it: position, rotation, scale.
type Columns<'a> = [&'a mut [f32]; 10];

/// D1 on the entities `lo..lo + out.len()`.
fn interpolate(previous: &States, last: &States, lo: usize, out: &mut Columns, alpha: f32) {
    let n = out[0].len();
    let a = f64::from(alpha);
    for ((o, p), l) in out[..3]
        .iter_mut()
        .zip(&previous.position)
        .zip(&last.position)
    {
        let (p, l) = (&p[lo..lo + n], &l[lo..lo + n]);
        for ((o, p), l) in o[..n].iter_mut().zip(p).zip(l) {
            *o = (p + (l - p) * a) as f32;
        }
    }
    let pr: [&[f32]; 4] = std::array::from_fn(|k| &previous.rotation[k][lo..lo + n]);
    let lr: [&[f32]; 4] = std::array::from_fn(|k| &last.rotation[k][lo..lo + n]);
    let [_, _, _, ox, oy, oz, ow, ..] = out;
    let (ox, oy, oz, ow) = (&mut ox[..n], &mut oy[..n], &mut oz[..n], &mut ow[..n]);
    for i in 0..n {
        let dot =
            pr[0][i] * lr[0][i] + pr[1][i] * lr[1][i] + pr[2][i] * lr[2][i] + pr[3][i] * lr[3][i];
        let sign = if dot < 0.0 { -1.0 } else { 1.0 };
        let q = [0, 1, 2, 3].map(|k| pr[k][i] + (sign * lr[k][i] - pr[k][i]) * alpha);
        let inverse = 1.0 / (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        ox[i] = q[0] * inverse;
        oy[i] = q[1] * inverse;
        oz[i] = q[2] * inverse;
        ow[i] = q[3] * inverse;
    }
    for ((o, p), l) in out[7..].iter_mut().zip(&previous.scale).zip(&last.scale) {
        let (p, l) = (&p[lo..lo + n], &l[lo..lo + n]);
        for ((o, p), l) in o[..n].iter_mut().zip(p).zip(l) {
            *o = p + (l - p) * alpha;
        }
    }
}

/// D2 on the entities `lo..lo + out.len()`.
fn publish(source: &Source, lo: usize, out: &mut [Record]) {
    let n = out.len();
    let s = &source.state;
    let [px, py, pz] = &s.position;
    let (px, py, pz) = (&px[lo..lo + n], &py[lo..lo + n], &pz[lo..lo + n]);
    let r: [&[f32]; 4] = std::array::from_fn(|k| &s.rotation[k][lo..lo + n]);
    let c: [&[f32]; 3] = std::array::from_fn(|k| &s.scale[k][lo..lo + n]);
    let index = &source.index[lo..lo + n];
    for (i, record) in out.iter_mut().enumerate() {
        let p = [px[i], py[i], pz[i]];
        let high = p.map(|v| v as f32);
        *record = Record {
            index: index[i],
            flags: 0,
            high,
            low: [0, 1, 2].map(|k| (p[k] - f64::from(high[k])) as f32),
            rotation: [r[0][i], r[1][i], r[2][i], r[3][i]],
            scale: [c[0][i], c[1][i], c[2][i]],
            reserve: 0,
        };
    }
}

/// `n` entities split into `t` ranges as even as can be: the first `n % t` take one more.
fn ranges(n: usize, t: usize) -> Vec<(usize, usize)> {
    let (base, extra) = (n / t, n % t);
    let mut lo = 0;
    (0..t)
        .map(|k| {
            let len = base + usize::from(k < extra);
            let range = (lo, len);
            lo += len;
            range
        })
        .collect()
}

/// Cuts `slice` into consecutive pieces of the given lengths.
fn cut<'a, T>(mut slice: &'a mut [T], lengths: &[(usize, usize)]) -> Vec<&'a mut [T]> {
    let mut pieces = Vec::with_capacity(lengths.len());
    for &(_, len) in lengths {
        let (head, tail) = slice.split_at_mut(len);
        pieces.push(head);
        slice = tail;
    }
    pieces
}

/// How a run (one turn of a series of the result) is timed.
struct Plan {
    samples: u64,
    sample: Duration,
    warmup: Duration,
    /// The last batches of the warm-up whose fastest pace sets the passes of a sample.
    compared: usize,
    /// The least time of a batch compared: shorter, the tick of the clock weighs on its pace.
    least_batch: Duration,
}

/// What a run gives: ns per pass, one per sample, the passes of a sample, and the pace that
/// set them.
struct Timed {
    ns_per_pass: Vec<f64>,
    passes_per_sample: u64,
    pace: Pace,
}

/// The pace a warm-up sets: the seconds of one pass, the time of the batch it was read on, and
/// whether no batch compared lasted the least batch (the fallback of [`warm_up`]).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Pace {
    per_pass: f64,
    batch: Duration,
    under_least_batch: bool,
}

/// The warm-up of a run: batches of passes doubling from one, until they have lasted
/// `warmup`. Returns the seconds of one pass at the fastest pace of the last `compared`
/// batches that lasted `least_batch` at least. A pace read slower than the samples run gives
/// fewer passes, so samples shorter than their time: the first batch holds the cold first pass
/// (caches, pages, branch history), and a batch on a loaded machine may hold a stop (a
/// preempted thread). The fastest of the last batches leaves both out unless every batch
/// compared holds them, wherever the stop falls among them. A third cause, a load through the
/// whole warm-up, or a CPU still ramping its frequency, slows every batch compared and is not
/// left out.
///
/// `least_batch` is tied to the clock, not to the warm-up: a short batch is read to the tick of
/// the clock, and may read 0 ns, a pace of nothing and samples of hours. When none of the last
/// batches lasted that long, the fastest of those that lasted more than zero. The last batch
/// always lasted more than zero (it is the one that ended the warm-up), so there is always one;
/// `None` only for a warm-up of zero, which runs no batch (the part's `run` refuses it). The
/// pace returned is never zero: the batch it comes from lasted 1 ns at least.
fn warm_up(
    warmup: Duration,
    (compared, least_batch): (usize, Duration),
    mut passes: impl FnMut(u64) -> Duration,
) -> Option<Pace> {
    // The batches double: a u64 of passes holds at most `u64::BITS` of them.
    let mut batches: Vec<(Duration, u64)> = Vec::with_capacity(u64::BITS as usize);
    let (mut batch, mut spent) = (1u64, Duration::ZERO);
    while spent < warmup {
        let took = passes(batch);
        spent += took;
        batches.push((took, batch));
        batch *= 2;
    }
    // The fastest pace of the last batches that lasted at least `floor`, and more than zero.
    let fastest = |floor: Duration, under_least_batch| {
        let floor = floor.max(Duration::from_nanos(1));
        batches
            .iter()
            .rev()
            .take(compared)
            .filter(|&&(took, _)| took >= floor)
            .map(|&(took, count)| Pace {
                per_pass: took.as_secs_f64() / count as f64,
                batch: took,
                under_least_batch,
            })
            .reduce(|a, b| if b.per_pass < a.per_pass { b } else { a })
    };
    fastest(least_batch, false)
        // None lasted `least_batch`: the fastest that lasted more than zero, which the last batch
        // did; marked, so the result says so.
        .or_else(|| fastest(Duration::ZERO, true))
}

/// The passes of a sample at the pace of `per_pass` seconds, which [`warm_up`] never gives at
/// zero: enough to last `sample`, one at least.
fn passes_to_last(sample: Duration, per_pass: f64) -> u64 {
    // The quotient of two finite positive numbers, rounded up.
    (sample.as_secs_f64() / per_pass).ceil().max(1.0) as u64
}

/// Times `kernel` over the chunks, one thread per chunk, the main thread on the first.
fn timed<C: Send>(
    chunks: Vec<(usize, C)>,
    kernel: &(dyn Fn(usize, &mut C, f32) + Sync),
    plan: &Plan,
) -> Result<Timed, String> {
    let go = Line(AtomicU64::new(0));
    let done = Line(AtomicU64::new(0));
    let quit = AtomicBool::new(false);
    let mut chunks = chunks.into_iter();
    let Some((lo0, mut first)) = chunks.next() else {
        return Ok(Timed {
            ns_per_pass: Vec::new(),
            passes_per_sample: 0,
            pace: Pace::default(),
        });
    };
    // The chunks left after the main thread's: one helper thread each.
    let helpers = chunks.len() as u64;
    thread::scope(|scope| {
        for (lo, mut chunk) in chunks {
            let (go, done, quit) = (&go, &done, &quit);
            scope.spawn(move || {
                let mut seen = 0;
                loop {
                    let asked = go.0.load(Ordering::Acquire);
                    if asked == seen {
                        if quit.load(Ordering::Acquire) {
                            break;
                        }
                        std::hint::spin_loop();
                        continue;
                    }
                    while seen < asked {
                        kernel(lo, &mut chunk, black_box(INTERPOLATION_T));
                        black_box(&mut chunk);
                        seen += 1;
                        done.0.fetch_add(1, Ordering::AcqRel);
                    }
                }
            });
        }
        let mut issued = 0u64;
        let mut passes = |count: u64| {
            let start = Instant::now();
            for _ in 0..count {
                issued += 1;
                go.0.store(issued, Ordering::Release);
                kernel(lo0, &mut first, black_box(INTERPOLATION_T));
                black_box(&mut first);
                while done.0.load(Ordering::Acquire) < issued * helpers {
                    std::hint::spin_loop();
                }
            }
            start.elapsed()
        };
        // The fastest pace of the last batches of the warm-up sets the passes of a sample.
        let Some(pace) = warm_up(plan.warmup, (plan.compared, plan.least_batch), &mut passes)
        else {
            quit.store(true, Ordering::Release);
            return Err("part D: a warm-up of zero gives no pace".to_owned());
        };
        let passes_per_sample = passes_to_last(plan.sample, pace.per_pass);
        let ns_per_pass = (0..plan.samples)
            .map(|_| whole_nanos(passes(passes_per_sample)) as f64 / passes_per_sample as f64)
            .collect();
        quit.store(true, Ordering::Release);
        Ok(Timed {
            ns_per_pass,
            passes_per_sample,
            pace,
        })
    })
}

/// The data of one size.
struct Data {
    previous: States,
    last: States,
    out: [Vec<f32>; 10],
    source: Source,
    records: Vec<Record>,
}

impl Data {
    fn new(n: usize, rng: &mut SplitMix64) -> Self {
        let previous = States::drawn(n, rng);
        let last = States::drawn(n, rng);
        // The index is a whole number below `n`, which a u32 holds for every size the command
        // accepts.
        let index = (0..n)
            .map(|i| u32::try_from(i).unwrap_or(u32::MAX))
            .collect();
        Data {
            source: Source {
                state: States::drawn(n, rng),
                index,
            },
            previous,
            last,
            out: std::array::from_fn(|_| vec![0.0; n]),
            records: vec![Record::default(); n],
        }
    }

    /// One run of `pass` on `threads` threads: one turn of its series in the result.
    fn run(&mut self, pass: &str, threads: usize, plan: &Plan) -> Result<Timed, String> {
        let n = self.records.len();
        let split = ranges(n, threads);
        if pass == fields::D1 {
            let mut columns: Vec<Vec<&mut [f32]>> = self
                .out
                .iter_mut()
                .map(|c| cut(c.as_mut_slice(), &split))
                .collect();
            let chunks: Vec<(usize, Columns)> = split
                .iter()
                .enumerate()
                .map(|(k, &(lo, _))| {
                    let cols: Columns = std::array::from_fn(|c| std::mem::take(&mut columns[c][k]));
                    (lo, cols)
                })
                .collect();
            let (previous, last) = (&self.previous, &self.last);
            timed(
                chunks,
                &|lo, cols: &mut Columns, alpha| interpolate(previous, last, lo, cols, alpha),
                plan,
            )
        } else {
            let pieces = cut(self.records.as_mut_slice(), &split);
            let chunks: Vec<(usize, &mut [Record])> =
                split.iter().map(|&(lo, _)| lo).zip(pieces).collect();
            let source = &self.source;
            timed(
                chunks,
                &|lo, out: &mut &mut [Record], _| publish(source, lo, out),
                plan,
            )
        }
    }
}

/// What the runs of one (pass, threads) gather: the ns per pass of every sample, and, one per
/// run, the passes of a sample, the time of the warm-up batch that set them, and whether that
/// batch was under the least batch.
#[derive(Clone, Default)]
struct Gathered {
    ns: Vec<f64>,
    passes_per_sample: Vec<u64>,
    pace_batch_ns: Vec<u64>,
    under_least_batch: Vec<bool>,
}

/// The throughput of `bytes` moved in `median_ns` nanoseconds; `null` (not measured) when the
/// median is not a positive number, as an empty case gives, never a throughput of 0.
fn bytes_per_second(bytes: u64, median_ns: f64) -> Value {
    if median_ns.is_finite() && median_ns > 0.0 {
        json!(bytes as f64 * NANOS_PER_SECOND as f64 / median_ns)
    } else {
        Value::Null
    }
}

/// Bytes read and written by one pass over one entity.
fn bytes(pass: &str) -> (u64, u64) {
    if pass == fields::D1 {
        (2 * STATE_BYTES, OUTPUT_BYTES)
    } else {
        (SOURCE_BYTES, RECORD_BYTES)
    }
}

pub fn run(r: &ParamsReader) -> Result<(Value, Value), String> {
    let passes = r.texts(fields::PASSES)?;
    if let Some(bad) = passes.iter().find(|p| *p != fields::D1 && *p != fields::D2) {
        return Err(bench_runner::unknown(fields::PASS, bad));
    }
    let sizes = r.counts(fields::SIZES)?;
    let threads = r.counts(fields::THREADS)?;
    if sizes.contains(&0) || threads.contains(&0) || passes.is_empty() {
        return Err("part D needs passes, sizes and thread counts above zero".into());
    }
    let runs = r.whole(fields::RUNS)?.max(1);
    let samples = r.whole(fields::SAMPLES)?;
    let sample = r.millis(fields::SAMPLE_MS)?;
    let warmup = r.millis(fields::WARMUP_MS)?;
    let compared = r.count(fields::WARMUP_BATCHES_COMPARED)?;
    let least_batch = r.micros(fields::LEAST_BATCH_US)?;
    if compared == 0 || warmup.is_zero() || least_batch.is_zero() {
        return Err(
            "part D needs a warm-up, compares one of its batches at least, and a least batch"
                .into(),
        );
    }
    let mut rng = SplitMix64::new(r.whole(fields::SEED)?);
    // The step of the clock that times the passes, read here: the noise rule needs it.
    let tick = bench_runner::clock_step_ns(r.whole(fields::TICK_CHANGES)?);
    let mut out = Vec::new();
    let mut raw = Vec::new();
    for &n in &sizes {
        let mut data = Data::new(n, &mut rng);
        let items = u64::try_from(n).map_err(|e| e.to_string())?;
        let cases: Vec<(&str, usize)> = passes
            .iter()
            .flat_map(|p| threads.iter().map(move |&t| (p.as_str(), t)))
            .collect();
        let mut gathered: Vec<Gathered> = vec![Gathered::default(); cases.len()];
        for run in 0..runs {
            for k in rng.order(cases.len()) {
                let (pass, t) = cases[k];
                eprintln!("D: {pass}, n = {n}, {t} threads, run {run}");
                let plan = Plan {
                    // The samples of a run: the first runs take one more when it does not divide.
                    samples: samples / runs + u64::from(run < samples % runs),
                    sample,
                    warmup,
                    compared,
                    least_batch,
                };
                let timed = data.run(pass, t, &plan)?;
                let g = &mut gathered[k];
                g.ns.extend(timed.ns_per_pass);
                g.passes_per_sample.push(timed.passes_per_sample);
                g.pace_batch_ns.push(whole_nanos(timed.pace.batch));
                g.under_least_batch.push(timed.pace.under_least_batch);
            }
        }
        let mut medians: Vec<(f64, f64)> = Vec::new();
        for ((pass, t), g) in cases.iter().zip(gathered) {
            let mut ns = g.ns;
            raw.push(json!({ fields::PASS: pass, fields::N: n, fields::THREADS: t, fields::NS_PER_PASS: ns }));
            ns.sort_by(f64::total_cmp);
            let summary = stats::summary(&ns);
            let (median, iqr) = bench_runner::median_iqr(&ns);
            medians.push((median, iqr));
            let (read, written) = bytes(pass);
            out.push(json!({
                fields::PASS: pass,
                fields::N: n,
                fields::THREADS: t,
                fields::NS_PER_PASS: summary,
                "passes_per_sample": g.passes_per_sample,
                "pace_batch_ns": g.pace_batch_ns,
                "pace_under_least_batch": g.under_least_batch,
                "bytes_read_per_pass": read * items,
                "bytes_written_per_pass": written * items,
                "bytes_per_second_at_median": bytes_per_second((read + written) * items, median),
            }));
        }
        // Where the throughput stops rising: the fewest threads whose median time per pass is in
        // the noise of the best one.
        for pass in &passes {
            let of_pass: Vec<usize> = (0..cases.len()).filter(|&k| cases[k].0 == pass).collect();
            let Some(&best) = of_pass
                .iter()
                .min_by(|&&a, &&b| medians[a].0.total_cmp(&medians[b].0))
            else {
                continue;
            };
            let mut by_threads = of_pass;
            by_threads.sort_by_key(|&k| cases[k].1);
            let flat = by_threads.iter().find(|&&k| {
                // Below the clock's resolution is not told apart either.
                matches!(
                    bench_runner::noise_gap(medians[k], medians[best], tick),
                    Gap::InTheNoise | Gap::BelowTheClock
                )
            });
            out.push(json!({
                fields::PASS: pass,
                fields::N: n,
                fields::FASTEST_THREADS: cases[best].1,
                "fewest_threads_in_the_noise_of_the_fastest": flat.map(|&k| cases[k].1),
            }));
        }
        black_box(&data.out);
        black_box(&data.records);
    }
    let per_entity = |pass: &str| {
        let (read, written) = bytes(pass);
        json!({ "read": read, "written": written })
    };
    Ok((
        json!({
            "bytes_per_entity": { fields::D1: per_entity(fields::D1), fields::D2: per_entity(fields::D2) },
            "record_size": std::mem::size_of::<Record>(),
            "record_align": std::mem::align_of::<Record>(),
            fields::CLOCK_TICK_NS: tick,
            "constants": {
                "position_half_range_m": POSITION_HALF_RANGE_M,
                "scale_range": [SCALE_RANGE.0, SCALE_RANGE.1],
                "interpolation_t": INTERPOLATION_T,
            },
            fields::SERIES: out,
        }),
        json!(raw),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throughput read at a median not measured (an empty case) is not measured either:
    /// `null`, never a throughput of 0.
    #[test]
    fn a_throughput_at_a_median_not_measured_is_null() {
        assert_eq!(bytes_per_second(64, 32.0), json!(2.0e9));
        assert_eq!(bytes_per_second(64, f64::NAN), Value::Null);
        assert_eq!(bytes_per_second(64, 0.0), Value::Null);
        assert_eq!(bytes_per_second(64, f64::INFINITY), Value::Null);
    }

    /// The least batch of these tests, a value of their own: 10 µs, the order of the command's
    /// default (`T3DD_PREP_FRAME_D_LEAST_BATCH_US`), which they do not read and need not follow.
    const TEST_LEAST_BATCH: Duration = Duration::from_micros(10);

    /// The seconds of one pass a warm-up that runs a batch at least sets; NaN, which no
    /// assertion matches, if it gives none.
    fn paced(
        warmup: Duration,
        least: (usize, Duration),
        passes: impl FnMut(u64) -> Duration,
    ) -> f64 {
        warm_up(warmup, least, passes).map_or(f64::NAN, |p| p.per_pass)
    }

    #[test]
    fn a_record_is_64_bytes_aligned_on_16() {
        assert_eq!(std::mem::size_of::<Record>() as u64, RECORD_BYTES);
        assert_eq!(std::mem::align_of::<Record>(), 16);
    }

    #[test]
    fn the_pace_of_a_sample_leaves_out_the_cold_first_pass() {
        // A cold first pass of 1 s, then 1 ms a pass: the warm-up of 2 s ends on a batch of 512.
        let mut batches = Vec::new();
        let per_pass = paced(Duration::from_secs(2), (3, TEST_LEAST_BATCH), |count| {
            batches.push(count);
            let cold = if batches.len() == 1 { 999 } else { 0 };
            Duration::from_millis(count + cold)
        });
        assert_eq!(batches.last(), Some(&512));
        assert_eq!(per_pass, 0.001);
        // A sample of 20 ms takes 20 passes, so lasts its 20 ms. Over the whole warm-up, the
        // cold pass would have set about 2 ms a pass, 11 passes, an 11 ms sample.
        assert_eq!(passes_to_last(Duration::from_millis(20), per_pass), 20);
        let whole = (1000.0 + 1022.0) / 1000.0 / 1023.0;
        assert_eq!(passes_to_last(Duration::from_millis(20), whole), 11);
        // One pass longer than the warm-up: it is the only batch; a sample is one pass at least.
        assert_eq!(
            paced(Duration::from_millis(1), (3, TEST_LEAST_BATCH), |_| {
                Duration::from_secs(1)
            }),
            1.0
        );
        assert_eq!(passes_to_last(Duration::from_millis(20), 1.0), 1);
    }

    #[test]
    fn a_preempted_last_batch_no_longer_shortens_the_samples() {
        // 1 ms a pass; the last batch of a warm-up of 100 ms (64 passes, after 1 to 32) is
        // preempted and runs at 10 ms a pass.
        let preempted = |count: u64| Duration::from_millis(if count == 64 { 640 } else { count });
        // On the last batch alone: 10 ms a pass, 2 passes, a sample of 2 ms where 20 were set.
        let alone = paced(Duration::from_millis(100), (1, TEST_LEAST_BATCH), preempted);
        assert_eq!(passes_to_last(Duration::from_millis(20), alone), 2);
        // The fastest of the last three: 1 ms a pass, 20 passes, a sample of its 20 ms.
        let fastest = paced(Duration::from_millis(100), (3, TEST_LEAST_BATCH), preempted);
        assert_eq!(fastest, 0.001);
        assert_eq!(passes_to_last(Duration::from_millis(20), fastest), 20);
        // More batches compared than ran: all of them.
        assert_eq!(
            paced(
                Duration::from_millis(100),
                (99, TEST_LEAST_BATCH),
                preempted
            ),
            0.001
        );
        // No batch ran: no pace.
        assert_eq!(
            warm_up(Duration::ZERO, (3, TEST_LEAST_BATCH), preempted),
            None
        );
    }

    #[test]
    fn a_batch_read_at_zero_never_sets_the_pace() {
        // One entity: the first batches run under a tick of the clock and read 0 ns; every
        // batch is compared.
        let read = |count: u64| {
            if count < 8 {
                Duration::ZERO
            } else {
                Duration::from_micros(count)
            }
        };
        let per_pass = paced(Duration::from_millis(1), (99, TEST_LEAST_BATCH), read);
        assert_eq!(per_pass, 1e-6);
        // About 20 000 passes, not the 2·10¹⁰ of a pace read at 0 ns.
        let passes = passes_to_last(Duration::from_millis(20), per_pass);
        assert!((20_000..=20_001).contains(&passes), "{passes}");
        // A batch read to a tick of the clock, under the least batch, is not compared either.
        let tick = |count: u64| {
            if count == 4 {
                Duration::from_nanos(41)
            } else {
                Duration::from_millis(count)
            }
        };
        // 16 ms of warm-up: batches 1, 2, 4 (one tick), 8, 16; the last three compared.
        assert_eq!(
            paced(Duration::from_millis(16), (3, TEST_LEAST_BATCH), tick),
            0.001
        );
        // No batch compared lasted the least batch: the fastest that lasted more than zero, here
        // the only one, 5 ns; the pace says so.
        let tiny = warm_up(Duration::from_nanos(5), (3, TEST_LEAST_BATCH), |_| {
            Duration::from_nanos(5)
        });
        assert_eq!(
            tiny,
            Some(Pace {
                per_pass: 5e-9,
                batch: Duration::from_nanos(5),
                under_least_batch: true,
            })
        );
        // A cold first pass of 99 ms, then a batch of 2 passes in 1 ms: that batch's own pace,
        // 0.5 ms a pass; the mean of the whole warm-up, 100 ms over 3 passes, would hold the cold
        // pass the pace leaves out.
        let cold_then_short = |count: u64| Duration::from_millis(if count == 1 { 99 } else { 1 });
        assert_eq!(
            paced(
                Duration::from_millis(100),
                (1, TEST_LEAST_BATCH),
                cold_then_short
            ),
            0.0005
        );
    }

    #[test]
    fn a_stop_in_any_of_the_last_batches_does_not_set_the_pace() {
        // The command's defaults (100 ms, the last 3 batches), the least batch of these tests
        // (10 µs), 1 µs a pass, a stop of 90 ms in one batch. In the batch of 1024, the warm-up
        // ends on the batch of 8192 and the last three take 2, 4 and 8 ms; in the batch of 4096,
        // 2, 94 and 8 ms; in the batch of 8192, 2, 4 and 98 ms. Each time, the fastest of the
        // three: 1 µs a pass, and samples of their 20 ms.
        for stop_in in [1024, 4096, 8192] {
            let stopped = |count: u64| {
                let stop = if count == stop_in { 90 } else { 0 };
                Duration::from_micros(count) + Duration::from_millis(stop)
            };
            let pace = warm_up(Duration::from_millis(100), (3, TEST_LEAST_BATCH), stopped);
            // The batch that set it lasted the least batch: not the fallback.
            let read = pace.map(|p| (p.per_pass, p.under_least_batch));
            assert_eq!(read, Some((1e-6, false)), "stop in {stop_in}");
            let per_pass = pace.map_or(f64::NAN, |p| p.per_pass);
            let passes = passes_to_last(Duration::from_millis(20), per_pass);
            assert!((20_000..=20_001).contains(&passes), "{stop_in}: {passes}");
        }
    }

    #[test]
    fn the_ranges_cover_every_entity_once() {
        assert_eq!(ranges(10, 3), vec![(0, 4), (4, 3), (7, 3)]);
        assert_eq!(ranges(2, 4), vec![(0, 1), (1, 1), (2, 0), (2, 0)]);
    }

    #[test]
    fn every_thread_count_writes_the_same_output() {
        let plan = Plan {
            samples: 1,
            sample: Duration::from_micros(10),
            warmup: Duration::from_micros(10),
            compared: 3,
            least_batch: TEST_LEAST_BATCH,
        };
        let mut data = Data::new(1001, &mut SplitMix64::new(5));
        assert!(data.run("D1", 1, &plan).is_ok());
        assert!(data.run("D2", 1, &plan).is_ok());
        let (out, records) = (data.out.clone(), data.records.clone());
        for t in [2, 3, 8] {
            data.out.iter_mut().for_each(|c| c.fill(0.0));
            data.records.fill(Record::default());
            let timed = data.run("D1", t, &plan);
            assert_eq!(timed.map(|x| x.ns_per_pass.len()), Ok(1));
            assert!(data.run("D2", t, &plan).is_ok());
            assert_eq!(data.out, out, "{t}");
            assert_eq!(data.records, records, "{t}");
        }
        // The output is the interpolation: unit rotations, positions between the two states.
        let i = 500;
        let q: f32 = (3..7).map(|c| out[c][i] * out[c][i]).sum();
        assert!((q - 1.0).abs() < 1e-5);
        let (p, l) = (data.previous.position[0][i], data.last.position[0][i]);
        let t = f64::from(INTERPOLATION_T);
        assert!((f64::from(out[0][i]) - (p + (l - p) * t)).abs() < 1e-2);
        let r = records[i];
        assert_eq!(r.index, 500);
        let x = data.source.state.position[0][i];
        assert!((f64::from(r.high[0]) + f64::from(r.low[0]) - x).abs() < 1e-6);
    }
}
