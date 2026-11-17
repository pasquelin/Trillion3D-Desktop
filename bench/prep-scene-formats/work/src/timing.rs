//! How a case is timed, the same for every case of the bench: warm-up, passes per sample,
//! samples taken in rounds whose order is drawn again at every round.

use crate::data::Rng;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// One timed case: a pass does the whole work once and checks its own result.
pub struct Timed<'a> {
    pub id: String,
    pub pass: Box<dyn FnMut() -> Result<(), String> + 'a>,
}

impl<'a> Timed<'a> {
    pub fn new(id: impl Into<String>, pass: impl FnMut() -> Result<(), String> + 'a) -> Self {
        Timed {
            id: id.into(),
            pass: Box::new(pass),
        }
    }
}

/// The settings of the timing, given by the bench's command.
#[derive(Clone, Copy)]
pub struct Protocol {
    pub samples: usize,
    pub sample: Duration,
    pub warmup: Duration,
    pub order_seed: u64,
}

impl Protocol {
    pub fn to_json(self) -> Value {
        json!({
            "samples": self.samples,
            "sample_ms": self.sample.as_millis(),
            "warmup_ms": self.warmup.as_millis(),
            "order_seed": self.order_seed,
        })
    }
}

/// Passes per sample. The warm-up runs a first, cold pass, then batches of passes, doubling,
/// each batch cut to end near the end of the warm-up at the pace measured so far: it lasts its
/// setting plus at most one pass, and at least one pass. The pace is that of every pass after
/// the cold one (the cold one alone while it is the only one): it sizes the batches, then a
/// sample runs as many passes as fill its least duration at that pace.
fn calibrate(case: &mut Timed, warmup: Duration, sample: Duration) -> Result<(u64, f64), String> {
    let start = Instant::now();
    (case.pass)()?;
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
            (case.pass)()?;
        }
        done += batch;
    };
    // Rounded up on purpose (a sample lasts at least its setting), at least one pass; `as`
    // saturates when a pass is too short for the clock.
    Ok((
        (sample.as_secs_f64() / pace).ceil().max(1.0) as u64,
        spent * 1e3,
    ))
}

/// Draws the order of a round again: a Fisher-Yates shuffle of `order` in place.
pub fn draw_order(order: &mut [usize], rng: &mut Rng) {
    for k in (1..order.len()).rev() {
        order.swap(k, rng.below(k + 1));
    }
}

/// The samples of `cases`, in nanoseconds per pass, one entry per case in the order given. An
/// untimed pass precedes every sample, so that it starts from its own data in the caches and
/// its own buffers grown, whatever ran before.
pub fn measure(cases: &mut [Timed], p: Protocol, label: &str) -> Result<Vec<Value>, String> {
    let mut passes = Vec::with_capacity(cases.len());
    for case in cases.iter_mut() {
        eprintln!("prep-scene-formats-work: warm-up {label} {}", case.id);
        passes.push(calibrate(case, p.warmup, p.sample)?);
    }
    let mut samples: Vec<Vec<f64>> = cases
        .iter()
        .map(|_| Vec::with_capacity(p.samples))
        .collect();
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut shuffle = Rng::new(p.order_seed, &format!("order {label}"));
    for _ in 0..p.samples {
        draw_order(&mut order, &mut shuffle);
        for &k in &order {
            let case = &mut cases[k];
            let count = passes[k].0;
            (case.pass)()?;
            let start = Instant::now();
            for _ in 0..count {
                (case.pass)()?;
            }
            let elapsed = start.elapsed().as_nanos() as f64;
            samples[k].push(elapsed / count as f64);
        }
    }
    Ok(cases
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
        .collect())
}
