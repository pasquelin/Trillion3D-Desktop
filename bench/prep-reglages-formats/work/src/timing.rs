//! How a case is timed, the same for every case: passes per sample calibrated, then rounds of
//! one sample per case in an order drawn again at every round; the first rounds are the
//! warm-up, not kept.

use crate::data::Rng;
use crate::fields;
use bench_runner::timing::{Call, Timed, passes_per_sample, sample_in_rounds};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// One timed case: its pass ([`Timed`]: it does the whole work once and checks its own result, a
/// sum, a length), and what the result says of it besides its samples.
pub struct Case<'a> {
    /// What the result says of it besides its samples.
    pub about: Value,
    /// Its identifier and its pass.
    pub timed: Timed<'a>,
}

impl<'a> Case<'a> {
    /// The case `id`, described by `about`, whose pass is `pass`.
    pub fn new(id: String, about: Value, pass: impl FnMut() -> Result<(), String> + 'a) -> Self {
        Case {
            about,
            timed: Timed::new(id, pass),
        }
    }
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
/// duration of a sample; that many passes ([`passes_per_sample`]) at the pace of that batch.
fn calibrate(case: &mut Timed, sample: Duration) -> Result<u64, String> {
    let mut batch = 1u64;
    loop {
        let start = Instant::now();
        for _ in 0..batch {
            (case.pass)(Call::Pass)?;
        }
        let spent = start.elapsed();
        if spent >= sample {
            return Ok(passes_per_sample(
                sample,
                spent.as_secs_f64() / batch as f64,
            ));
        }
        batch = batch.saturating_mul(2);
    }
}

/// The samples of `cases`, in nanoseconds per pass: each case calibrated, then the rounds of
/// warm-up, not kept, and the rounds kept ([`sample_in_rounds`]).
pub fn measure(cases: Vec<Case>, p: Protocol) -> Result<Vec<Value>, String> {
    let (abouts, mut timed): (Vec<Value>, Vec<Timed>) =
        cases.into_iter().map(|c| (c.about, c.timed)).unzip();
    let mut passes = Vec::with_capacity(timed.len());
    for case in &mut timed {
        bench_runner::say!("calibrating {}", case.id);
        passes.push(calibrate(case, p.sample)?);
    }
    let order = Rng::new(p.order_seed, "order").into_split_mix();
    let samples = sample_in_rounds(&mut timed, &passes, (p.warmup_samples, p.samples), order)?;
    Ok(abouts
        .into_iter()
        .zip(&timed)
        .zip(samples)
        .zip(passes)
        .map(|(((mut out, case), s), count)| {
            out[fields::ID] = json!(case.id);
            out[fields::PASSES_PER_SAMPLE] = json!(count);
            out[fields::SAMPLES_NS_PER_PASS] = json!(s);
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
        let cases = vec![
            Case::new("a".into(), json!({}), || {
                first[0] += 1;
                Ok(())
            }),
            Case::new("b".into(), json!({ "part": "F1" }), || {
                second[0] += 1;
                Ok(())
            }),
        ];
        let p = Protocol {
            samples: 3,
            warmup_samples: 2,
            sample: Duration::from_micros(50),
            order_seed: 1,
        };
        let out = measure(cases, p).unwrap_or_default();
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
        let cases = vec![Case::new("x".into(), json!({}), || Err("wrong sum".into()))];
        let p = Protocol {
            samples: 1,
            warmup_samples: 0,
            sample: Duration::from_micros(1),
            order_seed: 1,
        };
        assert_eq!(measure(cases, p).err(), Some("wrong sum".into()));
    }
}
