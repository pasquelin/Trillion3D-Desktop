//! A timed load of one candidate: one pass does the load's work once on data built before
//! (no generation in a pass). Most loads time the whole pass; some time only a part of it (the
//! reader of A6, the writer and the reader of B2 apart, creation and destruction of A5 apart),
//! the rest of the pass untimed: each says what each of its metrics counts.

use crate::class::Tally;
use crate::components::{Position, Velocity, step_of_pass};
use crate::fields;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a metric of a load counts.
#[derive(Clone, Debug)]
pub struct Metric {
    pub name: &'static str,
    /// What one unit is: an entity, a read, a change, a row…
    pub unit: &'static str,
    /// Units of one pass: a sample is the metric's time divided by its passes and by this.
    pub per_pass: u64,
}

impl Metric {
    pub fn new(name: &'static str, unit: &'static str, per_pass: usize) -> Metric {
        Metric {
            name,
            unit,
            per_pass: per_pass as u64,
        }
    }
}

/// One load of one candidate, ready to be timed.
pub trait Kernel {
    fn metrics(&self) -> Vec<Metric>;
    /// Runs `passes` passes, adding the time of each metric to `times` (in the order of
    /// [`Kernel::metrics`]).
    fn run(&mut self, passes: u64, times: &mut [Duration]);
    /// The time the clock read in `times` (as [`Kernel::run`] fills them), on which a sample
    /// is calibrated: by default the sum of the metrics, each timed apart; a load whose
    /// metric contains others counts that one alone.
    fn timed(&self, times: &[Duration]) -> Duration {
        times.iter().sum()
    }
    /// Whether the passes did the work announced, checked outside the timed region.
    fn check(&mut self) -> Result<(), String>;
    /// Facts the load publishes beside its times (a result to compare between candidates).
    fn facts(&mut self) -> Value {
        Value::Null
    }
}

/// The check of a load whose pass ends on a sum: `last`, the sum of the last pass, has the bits of
/// `expected` (`bits` reads them), or the error says both.
pub fn check_exact<T: Copy + std::fmt::Debug + std::fmt::Display>(
    last: Option<T>,
    expected: T,
    bits: impl Fn(T) -> u64,
) -> Result<(), String> {
    match last {
        Some(sum) if bits(sum) == bits(expected) => Ok(()),
        got => Err(format!("sum {got:?}, expected {expected}")),
    }
}

/// Times `passes` calls of `pass` as one metric.
pub fn timed_passes(times: &mut [Duration], passes: u64, mut pass: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..passes {
        pass();
    }
    if let Some(t) = times.first_mut() {
        *t += start.elapsed();
    }
}

/// Times `passes` calls of `pass` as one metric, the pass number given to each.
pub fn timed_whole(times: &mut [Duration], passes: u64, done: &mut u64, mut pass: impl FnMut(u64)) {
    timed_passes(times, passes, || {
        pass(*done);
        *done += 1;
    });
}

/// A load timed whole, one metric: `pass` runs a pass with the step of its rank; `check` is
/// given the state and the number of passes run.
struct Simple<S, F, C> {
    state: S,
    pass: F,
    check: C,
    metric: Metric,
    passes: u64,
    failed: bool,
}

impl<S, F, C> Kernel for Simple<S, F, C>
where
    F: FnMut(&mut S, f32) -> bool,
    C: Fn(&S, u64) -> Result<(), String>,
{
    fn metrics(&self) -> Vec<Metric> {
        vec![self.metric.clone()]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let (state, pass, failed) = (&mut self.state, &mut self.pass, &mut self.failed);
        timed_whole(times, passes, &mut self.passes, |p| {
            *failed |= !pass(state, step_of_pass(p));
        });
    }

    fn check(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("a pass failed".into());
        }
        (self.check)(&self.state, self.passes)
    }
}

pub fn simple<S: 'static>(
    state: S,
    metric: Metric,
    pass: impl FnMut(&mut S, f32) -> bool + 'static,
    check: impl Fn(&S, u64) -> Result<(), String> + 'static,
) -> Box<dyn Kernel> {
    Box::new(Simple {
        state,
        pass,
        check,
        metric,
        passes: 0,
        failed: false,
    })
}

/// One case: a load of one candidate in one form.
pub struct Case {
    pub part: &'static str,
    pub op: &'static str,
    pub n: usize,
    pub candidate: &'static str,
    pub form: String,
    /// How the candidate does the load: its own interface, or a loop the bench writes with
    /// it.
    pub how: &'static str,
    /// Facts of the configuration: threads, chunk size, fraction of changed rows…
    pub config: Value,
    pub kernel: Box<dyn Kernel>,
    /// The class of service its threads pose and read back (A7), when they pose one.
    pub classes: Option<Arc<Tally>>,
}

/// What the cases of one group share: the part, the load, the size and the configuration.
pub struct GroupFields {
    pub part: &'static str,
    pub op: &'static str,
    pub n: usize,
    pub config: Value,
}

impl GroupFields {
    /// A case of the group.
    pub fn case(
        &self,
        candidate: &'static str,
        form: String,
        how: &'static str,
        kernel: Box<dyn Kernel>,
    ) -> Case {
        Case {
            part: self.part,
            op: self.op,
            n: self.n,
            candidate,
            form,
            how,
            config: self.config.clone(),
            kernel,
            classes: None,
        }
    }
}

impl Case {
    pub fn id(&self) -> String {
        format!(
            "{}/{}/n={}/{}/{}",
            self.part, self.op, self.n, self.candidate, self.form
        )
    }

    pub fn meta(&self) -> Value {
        json!({
            fields::ID: self.id(),
            fields::PART: self.part,
            fields::OP: self.op,
            fields::N: self.n,
            fields::CANDIDATE: self.candidate,
            fields::FORM: self.form,
            "how": self.how,
            fields::CONFIG: self.config,
        })
    }
}

/// The check of an integration load (`p += v * dt` each pass, the step alternating): a few
/// entities, replayed from their start for as many passes as the candidate ran; the
/// candidate's positions must be the same bit for bit.
pub struct IntegrationCheck {
    /// (rank of the entity in the order of creation, start position, velocity).
    sampled: Vec<(usize, Position, Velocity)>,
}

/// Entities replayed by a check, about: enough to cover every chunk of the smaller worlds and
/// the two ends of every world, few enough for a replay of every pass to stay short.
const CHECKED_ENTITIES: usize = 64;

/// The ranks a check reads among `n` entities: about [`CHECKED_ENTITIES`], evenly spread, the
/// last one always among them, none twice.
pub fn sampled_ranks(n: usize) -> impl Iterator<Item = usize> {
    let step = (n / CHECKED_ENTITIES).max(1);
    (0..n)
        .step_by(step)
        .chain(n.checked_sub(1).filter(|last| last % step != 0))
}

impl IntegrationCheck {
    pub fn new(positions: &[Position], velocities: &[Velocity]) -> IntegrationCheck {
        IntegrationCheck {
            sampled: sampled_ranks(positions.len())
                .map(|i| (i, positions[i], velocities[i]))
                .collect(),
        }
    }

    /// Compares the position of each sampled entity after `passes` with its replay.
    pub fn verify(
        &self,
        passes: u64,
        position_of: impl Fn(usize) -> Option<Position>,
    ) -> Result<(), String> {
        for &(i, start, v) in &self.sampled {
            let mut expected = start;
            for pass in 0..passes {
                expected = expected.integrated(&v, step_of_pass(pass));
            }
            match position_of(i) {
                Some(got) if got == expected => {}
                got => {
                    return Err(format!(
                        "entity {i} after {passes} passes: {got:?}, expected {expected:?}"
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missed_pass_fails_the_check() {
        let p = vec![
            Position {
                x: 1.0,
                y: 2.0,
                z: 3.0
            };
            10
        ];
        let v = vec![
            Velocity {
                x: 1.5,
                y: 0.25,
                z: 3.0
            };
            10
        ];
        let check = IntegrationCheck::new(&p, &v);
        let after = |passes: u64| {
            let mut q = p[0];
            for pass in 0..passes {
                q = q.integrated(&v[0], step_of_pass(pass));
            }
            q
        };
        assert!(check.verify(3, |_| Some(after(3))).is_ok());
        assert!(check.verify(3, |_| Some(after(2))).is_err());
        assert!(check.verify(3, |_| None).is_err());
    }

    #[test]
    fn the_sampled_ranks_end_on_the_last_once() {
        let ranks: Vec<usize> = sampled_ranks(130).collect();
        assert_eq!(
            (ranks.len(), ranks.first(), ranks.last()),
            (66, Some(&0), Some(&129))
        );
        assert!(ranks.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(sampled_ranks(129).last(), Some(128));
        assert_eq!(sampled_ranks(129).filter(|&r| r == 128).count(), 1);
        assert_eq!(sampled_ranks(0).count(), 0);
    }
}
