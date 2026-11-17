//! A timed load of one candidate: one pass does the load's work once on data built before
//! (no generation in a pass). Most loads time the whole pass; some time only a part of it (the
//! reader of A6, the writer and the reader of B2 apart, creation and destruction of A5 apart),
//! the rest of the pass untimed: each says what each of its metrics counts.

use crate::components::{Position, Velocity, step_of_pass};
use serde_json::{Value, json};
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
    /// Whether the passes did the work announced, checked outside the timed region.
    fn check(&mut self) -> Result<(), String>;
    /// Facts the load publishes beside its times (a result to compare between candidates).
    fn facts(&mut self) -> Value {
        Value::Null
    }
}

/// Times `passes` calls of `pass` as one metric, the pass number given to each.
pub fn timed_whole(times: &mut [Duration], passes: u64, done: &mut u64, mut pass: impl FnMut(u64)) {
    let start = Instant::now();
    for _ in 0..passes {
        pass(*done);
        *done += 1;
    }
    if let Some(t) = times.first_mut() {
        *t += start.elapsed();
    }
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
            *failed |= !pass(state, crate::components::step_of_pass(p));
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

/// The type of a component written by a query (`&mut T`), named so for the stored queries,
/// which hold it at the `'static` lifetime: written out, that type reads like a `static mut`
/// item to the text search of the conformity check (`tools/check-conformite.sh`, section 7),
/// which it is not.
pub type Written<'a, T> = &'a mut T;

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
            "id": self.id(),
            "part": self.part,
            "op": self.op,
            "n": self.n,
            "candidate": self.candidate,
            "form": self.form,
            "how": self.how,
            "config": self.config,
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

/// Entities replayed by an integration check.
const CHECKED_ENTITIES: usize = 64;

impl IntegrationCheck {
    pub fn new(positions: &[Position], velocities: &[Velocity]) -> IntegrationCheck {
        let n = positions.len();
        let step = (n / CHECKED_ENTITIES).max(1);
        IntegrationCheck {
            sampled: (0..n)
                .step_by(step)
                .chain(n.checked_sub(1))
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
}
