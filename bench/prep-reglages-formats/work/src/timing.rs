//! How a case is timed, the same for every case: passes per sample calibrated, then rounds of
//! one sample per case in an order drawn again at every round; the first rounds are the
//! warm-up, not kept.

use crate::data::Rng;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// One timed case: a pass does the whole work once and checks its own result (a sum, a
/// length), so that no pass can be skipped or do less than announced.
pub struct Timed<'a> {
    /// Its identifier in the result.
    pub id: String,
    /// What the result says of it besides its samples.
    pub about: Value,
    /// One pass.
    pub pass: Box<dyn FnMut() -> Result<(), String> + 'a>,
}

/// The settings of the timing, given by the bench's command.
#[derive(Clone, Copy)]
pub struct Protocol {
    /// Samples kept per case.
    pub samples: usize,
    /// Rounds of warm-up before them, one sample per case each, not kept.
    pub warmup_samples: usize,
    /// The least duration of a sample.
    pub sample: Duration,
    /// The seed of the order of the cases in a round.
    pub order_seed: u64,
}

/// Passes per sample: batches of passes, doubling, until one lasts at least the least
/// duration of a sample; that many passes, at least one.
fn calibrate(case: &mut Timed, sample: Duration) -> Result<u64, String> {
    let mut batch = 1u64;
    loop {
        let start = Instant::now();
        for _ in 0..batch {
            (case.pass)()?;
        }
        let spent = start.elapsed();
        if spent >= sample {
            let per_pass = spent.as_secs_f64() / batch as f64;
            // Rounded up on purpose: a sample lasts at least its setting.
            return Ok((sample.as_secs_f64() / per_pass).ceil().max(1.0) as u64);
        }
        batch = batch.saturating_mul(2);
    }
}

/// The samples of `cases`, in nanoseconds per pass. Each sample is preceded by one untimed
/// pass, so that it starts from its own data in the caches whatever case ran before.
pub fn measure(cases: &mut [Timed], p: Protocol) -> Result<Vec<Value>, String> {
    let mut passes = Vec::with_capacity(cases.len());
    for case in cases.iter_mut() {
        eprintln!("prep-reglages-formats-work: calibrating {}", case.id);
        passes.push(calibrate(case, p.sample)?);
    }
    let mut samples: Vec<Vec<f64>> = cases
        .iter()
        .map(|_| Vec::with_capacity(p.samples))
        .collect();
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut shuffle = Rng::new(p.order_seed, "order");
    for round in 0..p.warmup_samples + p.samples {
        for k in (1..order.len()).rev() {
            order.swap(k, shuffle.below(k + 1));
        }
        for &k in &order {
            let case = &mut cases[k];
            (case.pass)()?;
            let start = Instant::now();
            for _ in 0..passes[k] {
                (case.pass)()?;
            }
            let elapsed = start.elapsed().as_nanos() as f64;
            if round >= p.warmup_samples {
                samples[k].push(elapsed / passes[k] as f64);
            }
        }
    }
    Ok(cases
        .iter()
        .zip(samples)
        .zip(passes)
        .map(|((case, s), count)| {
            let mut out = case.about.clone();
            out["id"] = json!(case.id);
            out["passes_per_sample"] = json!(count);
            out["samples_ns_per_pass"] = json!(s);
            out
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_up_rounds_are_not_kept_and_every_pass_runs() {
        let mut runs = [0u64; 2];
        let (first, second) = runs.split_at_mut(1);
        let mut cases = vec![
            Timed {
                id: "a".into(),
                about: json!({}),
                pass: Box::new(|| {
                    first[0] += 1;
                    Ok(())
                }),
            },
            Timed {
                id: "b".into(),
                about: json!({ "part": "F1" }),
                pass: Box::new(|| {
                    second[0] += 1;
                    Ok(())
                }),
            },
        ];
        let p = Protocol {
            samples: 3,
            warmup_samples: 2,
            sample: Duration::from_micros(50),
            order_seed: 1,
        };
        let out = measure(&mut cases, p).unwrap_or_default();
        drop(cases);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1]["part"], "F1");
        for case in &out {
            assert_eq!(
                case["samples_ns_per_pass"].as_array().map(Vec::len),
                Some(3)
            );
        }
        assert!(runs.iter().all(|&r| r >= 5 * 2));
    }

    #[test]
    fn a_failing_pass_stops_the_measure() {
        let mut cases = vec![Timed {
            id: "x".into(),
            about: json!({}),
            pass: Box::new(|| Err("wrong sum".into())),
        }];
        let p = Protocol {
            samples: 1,
            warmup_samples: 0,
            sample: Duration::from_micros(1),
            order_seed: 1,
        };
        assert_eq!(measure(&mut cases, p).err(), Some("wrong sum".into()));
    }
}
