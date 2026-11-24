//! How a case is timed, the same for every case: a warm-up that sets the passes of a sample,
//! then samples taken in rounds whose order is drawn again at every round; before each sample,
//! out of the time, the case is told the sample starts, then runs one untimed pass. A pass is one
//! image: every curve evaluated once.

use crate::curves::Rng;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// What a case is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    /// One pass: one image evaluated.
    Pass,
    /// Sample `k` starts, out of the time: the case sets its play back to the images every case
    /// starts sample `k` with, so that the cases compared are compared on the same images.
    Sample(usize),
}

/// One timed case.
pub struct Timed<'a> {
    pub id: String,
    pub pass: Box<dyn FnMut(Call) + 'a>,
}

/// The settings of the timing, given by the bench's command.
#[derive(Clone, Copy)]
pub struct Protocol {
    pub samples: usize,
    pub sample: Duration,
    pub warmup: Duration,
    pub order_seed: u64,
}

/// Passes per sample, and the time the warm-up took (ms). The warm-up runs a first, cold pass,
/// then batches of passes, doubling, each cut to end near the end of the warm-up at the pace
/// measured so far; a sample then runs as many passes as fill its least duration at that pace
/// (at least one).
fn calibrate(case: &mut Timed, warmup: Duration, sample: Duration) -> (u64, f64) {
    let start = Instant::now();
    (case.pass)(Call::Pass);
    let cold = start.elapsed().as_secs_f64();
    let (mut done, mut batch) = (1u64, 1u64);
    let (pace, spent) = loop {
        let elapsed = start.elapsed();
        let spent = elapsed.as_secs_f64();
        let pace = if done > 1 {
            (spent - cold) / (done - 1) as f64
        } else {
            spent
        };
        if elapsed >= warmup {
            break (pace, spent);
        }
        let room = warmup.saturating_sub(elapsed).as_secs_f64();
        // Truncated on purpose: the whole passes that fit; `as` saturates.
        let fits = if pace > 0.0 {
            (room / pace) as u64
        } else {
            u64::MAX
        };
        batch = batch.saturating_mul(2).min(fits).max(1);
        for _ in 0..batch {
            (case.pass)(Call::Pass);
        }
        done += batch;
    };
    // Rounded up on purpose (a sample lasts at least its setting), at least one pass; `as`
    // saturates when a pass is too short for the clock.
    (
        (sample.as_secs_f64() / pace).ceil().max(1.0) as u64,
        spent * 1e3,
    )
}

/// A Fisher-Yates shuffle of `order` in place.
fn draw_order(order: &mut [usize], rng: &mut Rng) {
    for k in (1..order.len()).rev() {
        // `k + 1` fits a u64, and the draw is at most `k`: no loss either way.
        order.swap(k, rng.below(k as u64 + 1) as usize);
    }
}

/// The samples of `cases`, in nanoseconds per pass, one entry per case in the order given.
pub fn measure(cases: &mut [Timed], p: Protocol, label: &str) -> Vec<Value> {
    let mut passes = Vec::with_capacity(cases.len());
    for case in cases.iter_mut() {
        eprintln!("prep-pistes-timed: warm-up {label} {}", case.id);
        passes.push(calibrate(case, p.warmup, p.sample));
    }
    let mut samples: Vec<Vec<f64>> = cases
        .iter()
        .map(|_| Vec::with_capacity(p.samples))
        .collect();
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut shuffle = Rng::new(p.order_seed, &format!("order {label}"));
    for sample in 0..p.samples {
        draw_order(&mut order, &mut shuffle);
        for &k in &order {
            let case = &mut cases[k];
            let count = passes[k].0;
            (case.pass)(Call::Sample(sample));
            (case.pass)(Call::Pass);
            let start = Instant::now();
            for _ in 0..count {
                (case.pass)(Call::Pass);
            }
            // Far under 2^53 ns: exact.
            let elapsed = start.elapsed().as_nanos() as f64;
            samples[k].push(elapsed / count as f64);
        }
    }
    cases
        .iter()
        .zip(samples)
        .zip(passes)
        .map(|((case, s), (count, warmup_spent))| {
            json!({
                "id": case.id,
                "passes_per_sample": count,
                "warmup_spent_ms": warmup_spent,
                "samples_ns_per_pass": s,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_gets_its_samples_and_a_shuffle_keeps_every_case() {
        let mut order: Vec<usize> = (0..6).collect();
        draw_order(&mut order, &mut Rng::new(1, "t"));
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..6).collect::<Vec<_>>());
        // `a` notes its calls in order; `b` counts its passes only.
        let (mut a, mut b) = (Vec::new(), 0u64);
        let mut cases = vec![
            Timed {
                id: "a".into(),
                pass: Box::new(|call| a.push(call)),
            },
            Timed {
                id: "b".into(),
                pass: Box::new(|call| {
                    if call == Call::Pass {
                        b += 1;
                    }
                }),
            },
        ];
        let p = Protocol {
            samples: 3,
            sample: Duration::from_micros(10),
            warmup: Duration::from_micros(10),
            order_seed: 2,
        };
        let out = measure(&mut cases, p, "test");
        drop(cases);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["id"], "a");
        assert_eq!(
            out[1]["samples_ns_per_pass"].as_array().map(Vec::len),
            Some(3)
        );
        // `b`: a warm-up pass at least, then for each of the 3 samples an untimed pass and its
        // timed ones.
        let b_passes = out[1]["passes_per_sample"].as_u64().unwrap_or(0);
        assert!(b_passes >= 1);
        assert!(b > 3 * (1 + b_passes), "{b} passes for {b_passes} a sample");
        // `a`: each sample started once, in order, after the warm-up's passes; between the start
        // of a sample and the next, its untimed pass and its timed ones at least, nothing else.
        let a_passes = out[0]["passes_per_sample"].as_u64().unwrap_or(0);
        assert!(a_passes >= 1);
        let starts: Vec<(usize, usize)> = a
            .iter()
            .enumerate()
            .filter_map(|(at, call)| match call {
                Call::Sample(k) => Some((at, *k)),
                Call::Pass => None,
            })
            .collect();
        assert_eq!(
            starts.iter().map(|(_, k)| *k).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(starts[0].0 >= 1, "the warm-up passes come first");
        let ends = starts.iter().skip(1).map(|(at, _)| *at).chain([a.len()]);
        for ((start, k), end) in starts.iter().zip(ends) {
            let passes = a[start + 1..end].len() as u64;
            assert!(
                passes > a_passes,
                "sample {k}: {passes} passes for {a_passes}"
            );
        }
    }
}
