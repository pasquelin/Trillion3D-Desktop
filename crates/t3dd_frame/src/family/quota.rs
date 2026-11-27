//! The state of the families in a world, and the parameter of their systems
//! (`docs/design/frame.md` §3.16 point 9): node 1 opens the step of each family — its clock,
//! its quota — and the plans of its systems read it through `StepQuota`.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{MonotonicClock, Nanos, PERMILLE, TickIndex};
use t3dd_ecs::query::AccessMode;
use t3dd_ecs::{AccessKey, EcsError, NeedBuild, NeedPlan, ResourceRead, RunCtx, SystemNeed};

use super::{Families, SystemFamily};
use crate::clock::SimClock;

/// Fixed (structure): the least quota of a step, one unit: a family always moves on, and the
/// duration of its units is measured again, even when one unit alone costs more than its
/// budget.
const LEAST_QUOTA: u32 = 1;

/// The units of a step whose budget is `budget_ns`, for units of a mean duration `mean_ns`:
/// as many as the budget holds, at least `LEAST_QUOTA`; `LEAST_QUOTA` while no duration was
/// measured.
pub fn next_quota(budget_ns: u64, mean_ns: f64) -> u32 {
    if mean_ns.is_nan() || mean_ns <= 0.0 {
        return LEAST_QUOTA;
    }
    let units = (budget_ns as f64 / mean_ns).floor();
    if units >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        (units as u32).max(LEAST_QUOTA)
    }
}

/// The step of one family: its clock, its quota, the mean duration of a unit, and what its
/// systems report of the step.
struct FamilyState {
    family: SystemFamily,
    clock: SimClock,
    quota: u32,
    mean_ns: f64,
    spent_ns: AtomicU64,
    served: AtomicU64,
}

/// The state of the families of a world, a resource written by node 1 at each step and read by
/// the plans of their systems.
pub struct FamilySteps {
    clock: MonotonicClock,
    weight: f64,
    families: Vec<FamilyState>,
}

impl FamilySteps {
    /// The state of `families`, whose mean durations follow each new measure by
    /// `quota_weight` (`frame.family.quota_weight`), measured on `clock`. Off the frame.
    pub fn new(families: &Families, quota_weight: f64, clock: MonotonicClock) -> Self {
        Self {
            clock,
            weight: quota_weight,
            families: families
                .iter()
                .map(|family| FamilyState {
                    family: *family,
                    clock: SimClock::default(),
                    quota: LEAST_QUOTA,
                    mean_ns: 0.0,
                    spent_ns: AtomicU64::new(0),
                    served: AtomicU64::new(0),
                })
                .collect(),
        }
    }

    /// Node 1 opens the step of `clock`, of `step_ns` nanoseconds: for each family, what its
    /// systems reported of the step before moves its mean duration, and its quota for this
    /// step follows its budget. No allocation.
    pub(crate) fn begin_step(&mut self, clock: SimClock, step_ns: u64) {
        let weight = self.weight;
        for state in &mut self.families {
            let served = core::mem::take(state.served.get_mut());
            let spent = core::mem::take(state.spent_ns.get_mut());
            if served > 0 {
                let sample = spent as f64 / served as f64;
                state.mean_ns = if state.mean_ns > 0.0 {
                    state.mean_ns + weight * (sample - state.mean_ns)
                } else {
                    sample
                };
            }
            state.clock = clock;
            let budget = u64::try_from(
                u128::from(step_ns) * u128::from(state.family.default_budget_permille)
                    / u128::from(PERMILLE),
            )
            .unwrap_or(u64::MAX);
            state.quota = next_quota(budget, state.mean_ns);
        }
    }

    /// The quota of the step of the family `name`.
    pub fn quota(&self, name: &str) -> Option<u32> {
        Some(self.find(name)?.quota)
    }

    /// The mean duration of a unit of the family `name`, in nanoseconds; 0 before a measure.
    pub fn mean_ns(&self, name: &str) -> Option<f64> {
        Some(self.find(name)?.mean_ns)
    }

    /// The place of the family `name`.
    fn position(&self, name: &str) -> Option<usize> {
        self.families
            .iter()
            .position(|state| state.family.name.as_str() == name)
    }

    /// The step of the family `name`.
    fn find(&self, name: &str) -> Option<&FamilyState> {
        self.families.get(self.position(name)?)
    }
}

/// What the parameter `StepQuota` keeps of its system: its family, its pass, its phase (the
/// rank of its node, which spreads the systems of a family over the steps of its cadence).
pub struct QuotaNeed {
    family: &'static str,
    pass: u32,
    phase: u32,
}

/// The parameter of a system of a family: the units it may serve at this step, and where it
/// reports those it served. Its gate shuts the node off the cadence of the family, past the
/// passes of the step, and when the quota is spent.
pub struct StepQuota<'w> {
    steps: ResourceRead<'w, FamilySteps>,
    at: usize,
    pass: u32,
    started: Nanos,
}

impl StepQuota<'_> {
    /// The step of the family.
    fn state(&self) -> Option<&FamilyState> {
        self.steps.families.get(self.at)
    }

    /// The units the system may serve at this step; what is left waits for the next.
    pub fn units(&self) -> u32 {
        self.state().map_or(0, |state| state.quota)
    }

    /// The pass of the step the node plays.
    pub fn pass(&self) -> u32 {
        self.pass
    }

    /// The step.
    pub fn tick(&self) -> TickIndex {
        self.state().map_or(TickIndex(0), |state| state.clock.tick)
    }

    /// The system served `units` units since it was given the parameter: what the next quota
    /// is computed from.
    pub fn served(&self, units: u32) {
        let elapsed = self.steps.clock.now().0.saturating_sub(self.started.0);
        if let Some(state) = self.state() {
            state.spent_ns.fetch_add(elapsed, Ordering::Relaxed);
            state.served.fetch_add(u64::from(units), Ordering::Relaxed);
        }
    }
}

impl<'w> SystemNeed for StepQuota<'w> {
    type State = QuotaNeed;
    type Item<'a, 'b>
        = StepQuota<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = need
            .types()
            .resources()
            .key_of::<FamilySteps>()
            .ok_or(EcsError::UnknownType)?;
        let family = need.family().ok_or(EcsError::UnknownType)?;
        need.accesses()
            .push(AccessKey::Resource(key), AccessMode::Read);
        need.accesses().changes_every_step();
        Ok(QuotaNeed {
            family,
            pass: need.pass(),
            phase: need.rank().0,
        })
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let Ok(steps) = plan.share().resource_read::<FamilySteps>() else {
            return false;
        };
        steps.find(state.family).is_some_and(|step| {
            state.pass < step.family.cadence.passes()
                && step.family.cadence.runs_at(step.clock, state.phase)
                && step.quota > 0
        })
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let steps = ctx.share().resource_read::<FamilySteps>()?;
        let at = steps.position(state.family).ok_or(EcsError::UnknownType)?;
        let started = steps.clock.now();
        Ok(StepQuota {
            steps,
            at,
            pass: state.pass,
            started,
        })
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;
    use core::sync::atomic::Ordering;

    use t3dd_base::{MonotonicClock, NameKey, TickIndex};

    use super::{FamilySteps, LEAST_QUOTA, next_quota};
    use crate::clock::{SimClock, SimInstant};
    use crate::family::{Families, FamilyCadence, SystemFamily};

    /// The nominal step of the test, at 120 steps a second.
    const STEP_NS: u64 = 8_333_333;

    /// The clock of step `tick`.
    fn clock(tick: u64) -> SimClock {
        SimClock {
            tick: TickIndex(tick),
            start: SimInstant(tick * STEP_NS),
            end: SimInstant((tick + 1) * STEP_NS),
        }
    }

    #[test]
    fn family_never_slows_the_step() -> Result<(), Box<dyn std::error::Error>> {
        let mut families = Families::new();
        families.declare(SystemFamily {
            name: NameKey::new("npc_decide")?,
            cadence: FamilyCadence::OneIn(NonZeroU32::MIN),
            default_budget_permille: 100,
        })?;
        let budget = STEP_NS * 100 / 1_000;
        let mut steps = FamilySteps::new(&families, 0.125, MonotonicClock::start());
        steps.begin_step(clock(0), STEP_NS);
        // Nothing measured yet: the least quota, to learn the cost of a unit.
        assert_eq!(steps.quota("npc_decide"), Some(LEAST_QUOTA));
        // Units of 10 µs, then 50 µs, then one unit past the whole budget: the units planned
        // for each step never take more than the budget at the mean cost learnt, and what
        // does not fit waits for the next step.
        let costs = [
            10_000_u64, 10_000, 50_000, 50_000, 50_000, 2_000_000, 2_000_000,
        ];
        for (tick, cost) in (1..).zip(costs) {
            let quota = u64::from(steps.quota("npc_decide").ok_or("the family")?);
            let state = steps.families.first().ok_or("the family")?;
            state.served.fetch_add(quota, Ordering::Relaxed);
            state.spent_ns.fetch_add(quota * cost, Ordering::Relaxed);
            steps.begin_step(clock(tick), STEP_NS);
            let quota = steps.quota("npc_decide").ok_or("the family")?;
            let mean = steps.mean_ns("npc_decide").ok_or("the family")?;
            assert!(mean > 0.0);
            assert!(
                f64::from(quota) * mean <= budget as f64 || quota == LEAST_QUOTA,
                "step {tick}: {quota} units of {mean} ns past {budget} ns"
            );
        }
        // The arithmetic of the quota: what the budget holds, at least one unit.
        assert_eq!(next_quota(budget, 0.0), LEAST_QUOTA);
        assert_eq!(next_quota(budget, 10_000.0), 83);
        assert_eq!(next_quota(budget, 1e9), LEAST_QUOTA);
        Ok(())
    }
}
