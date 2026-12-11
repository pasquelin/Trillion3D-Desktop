//! How a bench times its cases, written once: the size of the batches of a warm-up and the passes
//! of a sample; a warm-up of a set duration; samples taken in rounds whose order is drawn again
//! at every round, each preceded, out of the time, by the start of the sample told to the case and
//! one untimed pass.
//!
//! What a bench calls a pass, how it warms a case that is not a [`Timed`], and what it writes of
//! its samples stay the bench's.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::split_mix::SplitMix64;

/// Fixed (structure): how much a batch of the warm-up grows over the last: doubled, so that the
/// warm-up takes of the order of log₂ n batches.
const BATCH_GROWTH: u64 = 2;

/// Fixed (math): the shortest pace of a pass, in seconds: a nanosecond, the finest step the clock
/// tells; a pass measured faster (a pace of 0) counts as one, so that a sample stays bounded.
const SHORTEST_PACE: f64 = 1e-9;

/// Fixed (math): milliseconds in a second.
const MS_PER_SECOND: f64 = 1e3;

/// What a case is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    /// One pass: the whole work of the case, once.
    Pass,
    /// The round `k` starts, out of the time: a case whose passes move on (a play, a cursor) sets
    /// them back to where every case starts round `k`, so that the cases compared are compared
    /// on the same work.
    Sample(usize),
}

/// One timed case: a pass does the whole work once and checks its own result, so that no pass
/// can be skipped or do less than announced.
pub struct Timed<'a> {
    /// Its identifier in the result.
    pub id: String,
    /// What it is asked.
    pub pass: Box<dyn FnMut(Call) -> Result<(), String> + 'a>,
}

impl<'a> Timed<'a> {
    /// A case whose pass is `pass`, which the start of a sample does not concern.
    pub fn new(id: impl Into<String>, mut pass: impl FnMut() -> Result<(), String> + 'a) -> Self {
        Timed {
            id: id.into(),
            pass: Box::new(move |call| match call {
                Call::Pass => pass(),
                Call::Sample(_) => Ok(()),
            }),
        }
    }
}

/// The settings of the timing, given by the bench's command.
#[derive(Clone, Copy, Debug)]
pub struct Protocol {
    /// Samples kept per case.
    pub samples: usize,
    /// The least duration of a sample.
    pub sample: Duration,
    /// The duration of the warm-up of a case.
    pub warmup: Duration,
    /// The seed of the order of the cases in a round.
    pub order_seed: u64,
}

impl Protocol {
    /// The protocol as a result writes it.
    pub fn to_json(self) -> Value {
        json!({
            "samples": self.samples,
            "sample_ms": self.sample.as_millis(),
            "warmup_ms": self.warmup.as_millis(),
            "order_seed": self.order_seed,
        })
    }
}

/// The passes of the next batch of a warm-up: twice the `last` (one when there was none), cut to
/// the whole passes that fit in `room` at `pace` seconds a pass, at least one; the warm-up then
/// lasts its setting plus at most one pass.
pub fn next_batch(last: u64, room: Duration, pace: f64) -> u64 {
    // Truncated on purpose: the whole passes that fit; `as` saturates.
    let fits = if pace > 0.0 {
        (room.as_secs_f64() / pace) as u64
    } else {
        u64::MAX
    };
    last.saturating_mul(BATCH_GROWTH).min(fits).max(1)
}

/// The passes of a sample at `pace` seconds a pass: as many as fill `sample`, rounded up (a sample
/// lasts at least its setting), at least one; a pace below a nanosecond counts as one.
pub fn passes_per_sample(sample: Duration, pace: f64) -> u64 {
    (sample.as_secs_f64() / pace.max(SHORTEST_PACE))
        .ceil()
        .max(1.0) as u64
}

/// How a warm-up counts its first pass, the cold one ([`warm_up_passes`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColdPass {
    /// Timed alone and left out of the pace; then batches of 2, 4, 8… passes. The warm-up may
    /// end on the cold pass when it outlasts the warm-up, its pace then the time spent.
    Apart,
    /// Timed alone and left out of the pace; then batches of 1, 2, 4… passes, one at least: the
    /// pace is always that of warm passes, and the warm-up lasts the longer of its setting and
    /// the cold pass, plus one warm pass at most. Until a warm batch ran, the pace that sizes it
    /// is the cold pass's.
    ApartThenWarm,
    /// Counted in the pace, as the first pass of the warm-up; then batches of 2, 4, 8… passes.
    Counted,
}

/// What a warm-up learnt ([`warm_up_passes`]).
#[derive(Clone, Copy, Debug)]
pub struct WarmUp {
    /// Seconds a pass, as [`ColdPass`] counts them.
    pub pace: f64,
    /// The passes the pace counts: those after the cold one, or every one ([`ColdPass::Counted`]).
    pub paced: u64,
    /// Seconds the warm-up took, the cold pass with it.
    pub spent: f64,
}

/// The one warm-up loop of the benches: a first pass, cold, then batches ([`next_batch`]) until
/// `warmup` is spent, the cold pass counted as `cold` says; `run` runs a batch and says whether
/// the warm-up goes on (`false`: it stops at once, on what it learnt so far).
fn warm_up_loop(run: &mut dyn FnMut(u64) -> bool, warmup: Duration, cold: ColdPass) -> WarmUp {
    let start = Instant::now();
    let mut going = run(1);
    let cold_spent = start.elapsed().as_secs_f64();
    let left_out = match cold {
        ColdPass::Counted => 0.0,
        ColdPass::Apart | ColdPass::ApartThenWarm => cold_spent,
    };
    // The passes the pace counts, and the last batch: the cold pass a batch of one, but where
    // the warm batches start at one.
    let (mut paced, mut batch) = match cold {
        ColdPass::Counted => (1u64, 1u64),
        ColdPass::Apart => (0, 1),
        ColdPass::ApartThenWarm => (0, 0),
    };
    loop {
        let elapsed = start.elapsed();
        let spent = elapsed.as_secs_f64();
        let pace = match (paced, cold) {
            (0, ColdPass::ApartThenWarm) => cold_spent,
            (0, _) => spent,
            _ => (spent - left_out) / paced as f64,
        };
        let warm_needed = cold == ColdPass::ApartThenWarm && paced == 0;
        if !going || (elapsed >= warmup && !warm_needed) {
            return WarmUp { pace, paced, spent };
        }
        batch = next_batch(batch, warmup.saturating_sub(elapsed), pace);
        going = run(batch);
        paced += batch;
    }
}

/// A warm-up of `warmup` ([`warm_up_loop`]), `run` running a batch of passes that may fail: the
/// first failure stops it and is returned. For a [`Timed`] case ([`warm_up`]).
pub(crate) fn warm_up_passes(
    run: &mut dyn FnMut(u64) -> Result<(), String>,
    warmup: Duration,
    cold: ColdPass,
) -> Result<WarmUp, String> {
    let mut failed = None;
    let warmed = warm_up_loop(
        &mut |batch| match run(batch) {
            Ok(()) => true,
            Err(why) => {
                failed = Some(why);
                false
            }
        },
        warmup,
        cold,
    );
    failed.map_or(Ok(warmed), Err)
}

/// A warm-up of `warmup` ([`warm_up_loop`]), `run` running a batch of passes that cannot fail:
/// for a program that runs its passes its own way (`prep-ecs/loops`, `prep-maths/kernels`).
pub fn warm_up_runs(run: &mut dyn FnMut(u64), warmup: Duration, cold: ColdPass) -> WarmUp {
    warm_up_loop(
        &mut |batch| {
            run(batch);
            true
        },
        warmup,
        cold,
    )
}

/// Passes per sample of `case`, and the time its warm-up took (ms): [`warm_up_passes`], the cold
/// pass apart ([`ColdPass::Apart`]).
pub fn warm_up(case: &mut Timed, warmup: Duration, sample: Duration) -> Result<(u64, f64), String> {
    let mut run = |batch: u64| -> Result<(), String> {
        for _ in 0..batch {
            (case.pass)(Call::Pass)?;
        }
        Ok(())
    };
    let warmed = warm_up_passes(&mut run, warmup, ColdPass::Apart)?;
    Ok((
        passes_per_sample(sample, warmed.pace),
        warmed.spent * MS_PER_SECOND,
    ))
}

/// The samples of `cases`, in nanoseconds per pass, `passes[k]` passes a sample for case `k`:
/// `discarded` rounds then `kept` rounds of one sample per case, in an order `order` draws again
/// at every round; the samples of the discarded rounds are not kept. Before each sample, out of
/// the time, the case is told the round starts ([`Call::Sample`], rounds counted from the first,
/// discarded or not), then runs one untimed pass, so that its sample starts from its own data in
/// the caches and its own buffers grown, whatever ran before.
pub fn sample_in_rounds(
    cases: &mut [Timed],
    passes: &[u64],
    (discarded, kept): (usize, usize),
    mut order: SplitMix64,
) -> Result<Vec<Vec<f64>>, String> {
    let mut samples: Vec<Vec<f64>> = cases.iter().map(|_| Vec::with_capacity(kept)).collect();
    let mut turn: Vec<usize> = (0..cases.len()).collect();
    for round in 0..discarded + kept {
        order.shuffle(&mut turn);
        for &k in &turn {
            let case = &mut cases[k];
            (case.pass)(Call::Sample(round))?;
            (case.pass)(Call::Pass)?;
            let start = Instant::now();
            for _ in 0..passes[k] {
                (case.pass)(Call::Pass)?;
            }
            // Far under 2^53 ns: exact.
            let elapsed = start.elapsed().as_nanos() as f64;
            if round >= discarded {
                samples[k].push(elapsed / passes[k] as f64);
            }
        }
    }
    Ok(samples)
}

/// The samples of `cases`, one entry per case in the order given: each case warmed up
/// ([`warm_up`], `program` saying so on the standard error with `label`), then sampled in rounds
/// ([`sample_in_rounds`], none discarded) in an order drawn from the seed of `p` and `label`.
pub fn measure(
    program: &str,
    cases: &mut [Timed],
    p: Protocol,
    label: &str,
) -> Result<Vec<Value>, String> {
    let mut warmed = Vec::with_capacity(cases.len());
    for case in cases.iter_mut() {
        eprintln!("{program}: warm-up {label} {}", case.id);
        warmed.push(warm_up(case, p.warmup, p.sample)?);
    }
    let passes: Vec<u64> = warmed.iter().map(|&(count, _)| count).collect();
    let order = SplitMix64::labelled(p.order_seed, &format!("order {label}"));
    let samples = sample_in_rounds(cases, &passes, (0, p.samples), order)?;
    Ok(cases
        .iter()
        .zip(samples)
        .zip(warmed)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The cold pass is counted as each bench asks: left out of the pace, one warm batch at least
    /// after it, or counted; a warm-up spent ends at once but for that warm batch. The batches
    /// start at 2 after the cold pass, or at 1 for [`ColdPass::ApartThenWarm`], then at most
    /// double; the pace counts every warm pass. Nothing here depends on the speed of the machine.
    #[test]
    fn a_warm_up_counts_its_cold_pass_as_asked() {
        let warmed = |cold: ColdPass| {
            let mut runs: Vec<u64> = Vec::new();
            let warmed = warm_up_runs(&mut |batch| runs.push(batch), Duration::ZERO, cold);
            (warmed.paced, runs)
        };
        assert_eq!(warmed(ColdPass::Apart), (0, vec![1]));
        assert_eq!(warmed(ColdPass::Counted), (1, vec![1]));
        assert_eq!(warmed(ColdPass::ApartThenWarm), (1, vec![1, 1]));
        // While the warm-up has room, the batches double from where they start (0 before the
        // first warm batch of `ApartThenWarm`): 1, 2, 4, 8…; cut to what the room holds.
        let room = Duration::from_secs(1);
        let grown: Vec<u64> = std::iter::successors(Some(0), |&last| {
            (last < 8).then(|| next_batch(last, room, 1e-9))
        })
        .collect();
        assert_eq!(grown, [0, 1, 2, 4, 8]);
        assert_eq!(next_batch(8, Duration::from_nanos(3), 1e-9), 3);
        // A pass that fails stops the warm-up with its error, at once.
        let mut calls = 0;
        let mut failing = |_: u64| -> Result<(), String> {
            calls += 1;
            Err("x".to_owned())
        };
        let failed = warm_up_passes(&mut failing, Duration::from_secs(60), ColdPass::Apart);
        assert_eq!(failed.map(|w| w.paced), Err("x".to_owned()));
        assert_eq!(calls, 1);
        // Over a warm-up that lasts, each batch at most twice the last, the pace over them all.
        for (cold, first) in [(ColdPass::Apart, 2), (ColdPass::ApartThenWarm, 1)] {
            let mut runs: Vec<u64> = Vec::new();
            let mut run = |batch: u64| {
                runs.push(batch);
                for pass in 0..batch {
                    std::hint::black_box(pass);
                }
            };
            let warmed = warm_up_runs(&mut run, Duration::from_millis(2), cold);
            assert_eq!(runs[0], 1);
            assert!(runs.len() == 1 || runs[1] <= first);
            assert!(
                runs.windows(2)
                    .skip(1)
                    .all(|w| w[1] >= 1 && w[1] <= 2 * w[0])
            );
            assert_eq!(warmed.paced, runs[1..].iter().sum::<u64>());
        }
    }

    #[test]
    fn a_batch_doubles_within_the_room_and_a_sample_has_a_pass() {
        assert_eq!(next_batch(0, Duration::from_secs(1), 0.1), 1);
        assert_eq!(next_batch(2, Duration::from_secs(1), 0.1), 4);
        assert_eq!(next_batch(8, Duration::from_secs(1), 0.25), 4);
        assert_eq!(next_batch(8, Duration::ZERO, 0.25), 1);
        assert_eq!(next_batch(3, Duration::from_secs(1), 0.0), 6);
        assert_eq!(passes_per_sample(Duration::from_secs(1), 0.3), 4);
        assert_eq!(passes_per_sample(Duration::ZERO, 0.3), 1);
        // A pace the clock could not see stays bounded: one pass a nanosecond.
        assert_eq!(
            passes_per_sample(Duration::from_secs(1), 0.0),
            1_000_000_000
        );
    }

    #[test]
    fn every_case_gets_its_samples_each_started_once_in_order() {
        // `a` notes its calls in order; `b` counts its passes only.
        let (mut a, mut b) = (Vec::new(), 0u64);
        let mut cases = vec![
            Timed {
                id: "a".into(),
                pass: Box::new(|call| {
                    a.push(call);
                    Ok(())
                }),
            },
            Timed::new("b", || {
                b += 1;
                Ok(())
            }),
        ];
        let p = Protocol {
            samples: 3,
            sample: Duration::from_micros(10),
            warmup: Duration::from_micros(10),
            order_seed: 2,
        };
        let out = measure("test", &mut cases, p, "test").unwrap_or_default();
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

    #[test]
    fn discarded_rounds_are_not_kept_and_a_failing_pass_stops() {
        let mut runs = 0u64;
        let mut cases = vec![Timed::new("x", || {
            runs += 1;
            Ok(())
        })];
        let samples = sample_in_rounds(&mut cases, &[2], (2, 3), SplitMix64::new(1));
        drop(cases);
        assert_eq!(samples.map(|s| s[0].len()), Ok(3));
        // 5 rounds of an untimed pass and 2 timed ones.
        assert_eq!(runs, 5 * 3);
        let mut failing = vec![Timed::new("y", || Err("wrong sum".into()))];
        assert_eq!(
            sample_in_rounds(&mut failing, &[1], (0, 1), SplitMix64::new(1)).err(),
            Some("wrong sum".into())
        );
    }
}
