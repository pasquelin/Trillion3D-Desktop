//! The state of the families in a world, and the parameter of their systems
//! (`docs/design/frame.md` §3.16 point 9, amendment 12 points 67 and 70 (c), (f)): node 1 opens
//! the step of each family — its clock, its passes, the rule of the entities due, its quota
//! and the share of each of its nodes — and the plans and tasks of its systems read it through
//! `StepQuota`.

use core::num::{NonZeroU32, NonZeroU64};
use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;
use t3dd_base::{MonotonicClock, Nanos, PERMILLE, TickIndex};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::AccessMode;
use t3dd_ecs::{
    AccessKey, EcsError, EntityHandle, NeedBuild, NeedPlan, ResourceRead, RunCtx, SystemNeed, World,
};
use t3dd_settings::{SettingSetDecl, SettingSetValue, SettingValue};

use super::{Families, FamilyCadence, SystemFamily};
use crate::clock::SimClock;
use crate::settings::FrameFamilySettings;

/// Fixed (structure): the least quota of a step for each node of the family that plays in it,
/// one unit: every pass of a family moves on, and the duration of its units is measured again,
/// even when one unit alone costs more than its budget.
const LEAST_QUOTA: u32 = 1;

/// The units of a step whose budget is `budget_ns`, for units of a mean duration `mean_ns`:
/// as many as the budget holds, at least `LEAST_QUOTA`; `LEAST_QUOTA` while no duration was
/// measured.
fn next_quota(budget_ns: u64, mean_ns: f64) -> u32 {
    if mean_ns.is_nan() || mean_ns <= 0.0 {
        return LEAST_QUOTA;
    }
    // The cast of a quotient that is not negative drops its fraction and saturates at
    // `u32::MAX`.
    ((budget_ns as f64 / mean_ns) as u32).max(LEAST_QUOTA)
}

/// Which entities are due at a step of a family of « one step in n »: those whose index plus
/// the step is a multiple of n. The divisor is prepared once, when n is known, and the step
/// once per step: a row costs a multiplication and a shift, never a division (the remainder by
/// a constant, from a 64-bit inverse).
#[derive(Clone, Copy, Debug)]
struct DueRule {
    modulus: NonZeroU32,
    inverse: u64,
    target: u32,
}

impl DueRule {
    /// The rule of one step in `modulus`.
    fn of(modulus: NonZeroU32) -> Self {
        Self {
            modulus,
            inverse: (u64::MAX / NonZeroU64::from(modulus)).wrapping_add(1),
            target: 0,
        }
    }

    /// The step `tick` opens: the remainder an entity due at it has.
    fn at_step(&mut self, tick: TickIndex) {
        let rest = u32::try_from(tick.0 % NonZeroU64::from(self.modulus)).unwrap_or(0);
        self.target = (self.modulus.get() - rest) % self.modulus;
    }

    /// Whether the entity of index `index` is due at the step opened.
    #[inline]
    fn due(self, index: u32) -> bool {
        let low = self.inverse.wrapping_mul(u64::from(index));
        let rest = (u128::from(low) * u128::from(self.modulus.get())) >> 64;
        rest == u128::from(self.target)
    }
}

/// What the nodes of a family report of a step, written by parallel nodes: kept alone on its
/// lines of cache (`CacheAligned`), so that two families never write the same line.
#[derive(Default)]
struct Reports {
    spent_ns: AtomicU64,
    served: AtomicU64,
}

/// The nodes of one family in the graph of the step: their ranks, pass by pass, and how many
/// there are in a pass. Made when the step is assembled.
#[derive(Clone, Debug, Default)]
pub(crate) struct FamilyNodes {
    pub(crate) ranks: Vec<u32>,
    pub(crate) members: u32,
}

/// The place of a node of a family: the family, in the order of the declarations, and the node
/// among the nodes of the family, in the order of their ranks.
#[derive(Clone, Copy, Debug)]
struct NodePlace {
    family: usize,
    slot: u32,
}

/// The step of one family.
struct FamilyState {
    family: SystemFamily,
    members: u32,
    open: bool,
    passes: NonZeroU32,
    passes_seen: Option<WorldVersion>,
    sub_step_ns: u64,
    quota: u32,
    active: u32,
    share: u32,
    extra: u32,
    due: Option<DueRule>,
    mean_ns: f64,
    reports: CacheAligned<Reports>,
}

impl FamilyState {
    /// The units of the node at place `slot` among the nodes of the family, in the order of
    /// their ranks: the quota shared among the nodes of the passes of the step, the remainder
    /// to the first; none past them.
    #[inline]
    fn share_of(&self, slot: u32) -> u32 {
        if slot >= self.active {
            0
        } else {
            self.share + u32::from(slot < self.extra)
        }
    }
}

/// The state of the families of a world, a resource written by node 1 at each step and read by
/// the plans and tasks of their systems.
pub struct FamilySteps {
    clock: MonotonicClock,
    tick: TickIndex,
    weight: f64,
    weight_seen: Option<WorldVersion>,
    families: Vec<FamilyState>,
    /// The place of the node of each rank of the graph that is in a family, made with the
    /// state: what the gate of a node reads, never a search.
    places: Vec<Option<NodePlace>>,
}

impl FamilySteps {
    /// The state of `families`, whose nodes in the graph are `nodes` (in the order of the
    /// families), measured on `clock`. Off the frame.
    pub(crate) fn new(families: &Families, nodes: &[FamilyNodes], clock: MonotonicClock) -> Self {
        let len = nodes
            .iter()
            .flat_map(|of| &of.ranks)
            .max()
            .and_then(|&rank| usize::try_from(rank).ok())
            .map_or(0, |rank| rank.saturating_add(1));
        let mut places = vec![None; len];
        for (family, of) in nodes.iter().enumerate().take(families.len()) {
            for (slot, &rank) in of.ranks.iter().enumerate() {
                if let (Ok(rank), Ok(slot)) = (usize::try_from(rank), u32::try_from(slot))
                    && let Some(place) = places.get_mut(rank)
                {
                    *place = Some(NodePlace { family, slot });
                }
            }
        }
        Self {
            clock,
            tick: TickIndex::default(),
            weight: FrameFamilySettings::default().quota_weight,
            weight_seen: None,
            families: families
                .iter()
                .zip(nodes)
                .map(|(family, nodes)| FamilyState {
                    family: *family,
                    members: nodes.members,
                    open: true,
                    passes: family.cadence.pass_bound(),
                    passes_seen: None,
                    sub_step_ns: 0,
                    quota: LEAST_QUOTA,
                    active: 0,
                    share: 0,
                    extra: 0,
                    due: match family.cadence {
                        FamilyCadence::OneIn(every) => Some(DueRule::of(every)),
                        FamilyCadence::EveryStep
                        | FamilyCadence::Rate(_)
                        | FamilyCadence::SubSteps(_) => None,
                    },
                    mean_ns: 0.0,
                    reports: CacheAligned::default(),
                })
                .collect(),
            places,
        }
    }

    /// The place of the node of rank `rank`, when it is in a family.
    #[inline]
    fn place(&self, rank: usize) -> Option<NodePlace> {
        self.places.get(rank).copied().flatten()
    }

    /// Node 1 opens the step of `clock`, of `step_ns` nanoseconds, in `world`: the settings of
    /// the families read again when their copy changed (`frame.family.quota_weight`, and the
    /// `n` of each family of sub-steps), then the step of each family. No allocation.
    pub(crate) fn open_in(world: &mut World, clock: SimClock, step_ns: u64) {
        let Ok(seen) = world.resource::<FamilySteps>() else {
            return;
        };
        let weight_seen = seen.weight_seen;
        let count = seen.families.len();
        drop(seen);
        let version = copy_version(world, FrameFamilySettings::DECL);
        if version.is_some() && version != weight_seen {
            let weight = read_copy(
                world,
                FrameFamilySettings::DECL,
                |copy| match copy.read(FrameFamilySettings::QUOTA_WEIGHT.field) {
                    SettingValue::Float(weight) => Some(weight),
                    _ => None,
                },
            );
            if let Ok(mut steps) = world.resource_mut::<FamilySteps>() {
                steps.weight_seen = version;
                if let Some(weight) = weight {
                    steps.weight = weight;
                }
            }
        }
        for at in 0..count {
            let reading = world.resource::<FamilySteps>().ok().and_then(|steps| {
                let state = steps.families.get(at)?;
                Some((state.family.passes?, state.passes_seen))
            });
            let Some((passes, seen)) = reading else {
                continue;
            };
            let version = copy_version(world, passes.set);
            if version.is_none() || version == seen {
                continue;
            }
            let value = read_copy(world, passes.set, passes.read);
            if let Ok(mut steps) = world.resource_mut::<FamilySteps>()
                && let Some(state) = steps.families.get_mut(at)
            {
                state.passes_seen = version;
                let bound = state.family.cadence.pass_bound();
                match value.and_then(NonZeroU32::new) {
                    Some(passes) if passes <= bound => state.passes = passes,
                    _ => t3dd_journal::journal!(
                        warn,
                        "frame",
                        "the passes of the family {} are out of the {} the step was compiled for: the passes before stay",
                        state.family.name.as_str(),
                        bound.get()
                    ),
                }
            }
        }
        if let Ok(mut steps) = world.resource_mut::<FamilySteps>() {
            steps.begin_step(clock, step_ns);
        }
    }

    /// Opens the step of `clock`, of `step_ns` nanoseconds: for each family, what its nodes
    /// reported of the step before moves its mean duration per unit, then its cadence, its
    /// entities due, its quota and the share of each of its nodes follow.
    fn begin_step(&mut self, clock: SimClock, step_ns: u64) {
        let weight = self.weight;
        self.tick = clock.tick;
        for state in &mut self.families {
            let served = core::mem::take(state.reports.served.get_mut());
            let spent = core::mem::take(state.reports.spent_ns.get_mut());
            if served > 0 {
                let sample = spent as f64 / served as f64;
                state.mean_ns = if state.mean_ns > 0.0 {
                    state.mean_ns + weight * (sample - state.mean_ns)
                } else {
                    sample
                };
            }
            state.open = state.family.cadence.runs_at(clock);
            if let Some(due) = state.due.as_mut() {
                due.at_step(clock.tick);
            }
            state.sub_step_ns = step_ns / NonZeroU64::from(state.passes);
            let budget = u64::try_from(
                u128::from(step_ns) * u128::from(state.family.default_budget_permille)
                    / u128::from(PERMILLE),
            )
            .unwrap_or(u64::MAX);
            state.active = state.members.saturating_mul(state.passes.get());
            // One unit at least for each node that plays: a pass is never left out.
            state.quota =
                next_quota(budget, state.mean_ns).max(state.active.saturating_mul(LEAST_QUOTA));
            if let (Some(share), Some(extra)) = (
                state.quota.checked_div(state.active),
                state.quota.checked_rem(state.active),
            ) {
                state.share = share;
                state.extra = extra;
            }
        }
    }

    /// The quota of the step of the family `name`: the units of all its nodes.
    pub fn quota(&self, name: &str) -> Option<u32> {
        Some(self.find(name)?.quota)
    }

    /// The passes of the step of the family `name`.
    pub fn passes(&self, name: &str) -> Option<u32> {
        Some(self.find(name)?.passes.get())
    }

    /// The mean duration of a unit of the family `name`, in nanoseconds; 0 before a measure.
    pub fn mean_ns(&self, name: &str) -> Option<f64> {
        Some(self.find(name)?.mean_ns)
    }

    /// The weight of a new measure in the mean durations.
    pub fn quota_weight(&self) -> f64 {
        self.weight
    }

    /// The step of the family `name`.
    fn find(&self, name: &str) -> Option<&FamilyState> {
        self.families
            .iter()
            .find(|state| state.family.name.as_str() == name)
    }
}

/// The version of the copy of `set` in `world`, if it reads that set.
fn copy_version(world: &World, set: &'static SettingSetDecl) -> Option<WorldVersion> {
    world.settings_version(set).ok().flatten()
}

/// What `read` gives of the copy of `set` in `world`.
fn read_copy<T>(
    world: &World,
    set: &'static SettingSetDecl,
    read: impl Fn(&dyn SettingSetValue) -> Option<T>,
) -> Option<T> {
    let mut value = None;
    let _ = world.with_settings(set, &mut |copy, _| value = read(copy));
    value
}

/// What the parameter `StepQuota` keeps of its node: its pass and its rank, by which the state
/// of the families gives its place.
pub struct QuotaNeed {
    pass: u32,
    rank: usize,
}

/// The parameter of a system of a family: the units its node may serve at this step, the
/// entities due, the passes and the duration of a sub-step, and where it reports what it
/// served. Its gate shuts the node off the rate of the family, past the passes of the step,
/// and when its share of the quota is nothing.
pub struct StepQuota<'w> {
    steps: ResourceRead<'w, FamilySteps>,
    at: usize,
    slot: u32,
    pass: u32,
    due: Option<DueRule>,
    started: Nanos,
}

impl StepQuota<'_> {
    /// The step of the family.
    #[inline]
    fn state(&self) -> Option<&FamilyState> {
        self.steps.families.get(self.at)
    }

    /// The units the node may serve at this step: its share of the quota of the family; what
    /// is left waits for the next step.
    pub fn units(&self) -> u32 {
        self.state().map_or(0, |state| state.share_of(self.slot))
    }

    /// Whether `entity` is due at this step: in a family of « one step in n », one entity in n,
    /// each at its own step; in any other family, every entity.
    #[inline]
    pub fn is_due(&self, entity: EntityHandle) -> bool {
        self.due.is_none_or(|due| due.due(entity.raw().index()))
    }

    /// The pass of the step the node plays.
    pub fn pass(&self) -> u32 {
        self.pass
    }

    /// The passes of this step.
    pub fn passes(&self) -> u32 {
        self.state().map_or(1, |state| state.passes.get())
    }

    /// The duration of one pass: the step divided by the passes, in nanoseconds.
    pub fn sub_step_ns(&self) -> u64 {
        self.state().map_or(0, |state| state.sub_step_ns)
    }

    /// The step.
    pub fn tick(&self) -> TickIndex {
        self.steps.tick
    }

    /// The node served `units` units since it was given the parameter: what the next quota of
    /// the family is computed from.
    pub fn served(&self, units: u32) {
        let elapsed = self.steps.clock.now().0.saturating_sub(self.started.0);
        if let Some(state) = self.state() {
            state.reports.spent_ns.fetch_add(elapsed, Ordering::Relaxed);
            state
                .reports
                .served
                .fetch_add(u64::from(units), Ordering::Relaxed);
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
        if need.family().is_none() {
            return Err(EcsError::UnknownType);
        }
        let rank = usize::try_from(need.rank().0).map_err(|_| EcsError::UnknownType)?;
        need.accesses()
            .push(AccessKey::Resource(key), AccessMode::Read);
        need.accesses().changes_every_step();
        Ok(QuotaNeed {
            pass: need.pass(),
            rank,
        })
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let Ok(steps) = plan.share().resource_read::<FamilySteps>() else {
            return false;
        };
        let Some(place) = steps.place(state.rank) else {
            return false;
        };
        steps.families.get(place.family).is_some_and(|step| {
            step.open && state.pass < step.passes.get() && step.share_of(place.slot) > 0
        })
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let steps = ctx.share().resource_read::<FamilySteps>()?;
        let place = steps.place(state.rank).ok_or(EcsError::UnknownType)?;
        let due = steps.families.get(place.family).and_then(|step| step.due);
        let started = steps.clock.now();
        Ok(StepQuota {
            steps,
            at: place.family,
            slot: place.slot,
            pass: state.pass,
            due,
            started,
        })
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::{MonotonicClock, NameKey, TickIndex};

    use super::{DueRule, FamilyNodes, FamilySteps, LEAST_QUOTA, next_quota};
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
    fn the_quota_is_shared_in_the_order_of_the_ranks() -> Result<(), Box<dyn std::error::Error>> {
        let mut families = Families::new();
        families.declare(SystemFamily {
            name: NameKey::new("physics_solve")?,
            cadence: FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(2)),
            default_budget_permille: 100,
            passes: None,
        })?;
        // Two systems, three passes: six nodes.
        let nodes = [FamilyNodes {
            ranks: vec![3, 4, 5, 6, 7, 8],
            members: 2,
        }];
        let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start());
        steps.begin_step(clock(0), STEP_NS);
        let state = steps.families.first().ok_or("the family")?;
        // The least quota, before any measure: one unit for each of the six nodes, none past
        // them.
        assert_eq!(state.quota, 6 * LEAST_QUOTA);
        let shares: Vec<u32> = (0..7).map(|slot| state.share_of(slot)).collect();
        assert_eq!(shares, vec![1, 1, 1, 1, 1, 1, 0]);
        // A unit of 10 µs measured: the budget of a tenth of the step, 833 333 ns, holds 83
        // units, 13 for each of the six nodes, and the remainder of five, one each, to the
        // first five in the order of their ranks.
        steps.families.first_mut().ok_or("the family")?.mean_ns = 10_000.0;
        steps.begin_step(clock(1), STEP_NS);
        let state = steps.families.first().ok_or("the family")?;
        assert_eq!(state.quota, 83);
        let shares: Vec<u32> = (0..6).map(|slot| state.share_of(slot)).collect();
        assert_eq!(shares, vec![14, 14, 14, 14, 14, 13]);
        assert_eq!(shares.iter().sum::<u32>(), 83);
        assert_eq!(next_quota(833_333, 10_000.0), 83);
        assert_eq!(next_quota(833_333, 1e9), LEAST_QUOTA);
        Ok(())
    }

    #[test]
    fn quota_weight_moves_the_mean() -> Result<(), Box<dyn std::error::Error>> {
        let mut families = Families::new();
        families.declare(SystemFamily {
            name: NameKey::new("crowd")?,
            cadence: FamilyCadence::EveryStep,
            default_budget_permille: 100,
            passes: None,
        })?;
        let nodes = [FamilyNodes {
            ranks: vec![2],
            members: 1,
        }];
        let mean_after = |weight: f64| -> Result<f64, Box<dyn std::error::Error>> {
            let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start());
            steps.weight = weight;
            let state = steps.families.first_mut().ok_or("the family")?;
            // A first measure of 1 000 ns a unit, then one of 3 000 ns.
            *state.reports.spent_ns.get_mut() = 10_000;
            *state.reports.served.get_mut() = 10;
            steps.begin_step(clock(0), STEP_NS);
            let state = steps.families.first_mut().ok_or("the family")?;
            *state.reports.spent_ns.get_mut() = 30_000;
            *state.reports.served.get_mut() = 10;
            steps.begin_step(clock(1), STEP_NS);
            Ok(steps.mean_ns("crowd").ok_or("the mean")?)
        };
        // The weight of the new measure: 1 000 + w × (3 000 − 1 000).
        assert_eq!(mean_after(0.125)?, 1_250.0);
        assert_eq!(mean_after(0.5)?, 2_000.0);
        Ok(())
    }

    #[test]
    fn entities_are_due_one_step_in_n() {
        for modulus in [1_u32, 3, 4, 7, 1_000] {
            let Some(every) = NonZeroU32::new(modulus) else {
                continue;
            };
            let mut rule = DueRule::of(every);
            for tick in [0_u64, 1, 5, 1_234_567] {
                rule.at_step(TickIndex(tick));
                for index in (0..2_000_u32).chain([u32::MAX - 3, u32::MAX - 1]) {
                    let expected = (u64::from(index) + tick) % u64::from(modulus) == 0;
                    assert_eq!(rule.due(index), expected, "{index} at {tick} mod {modulus}");
                }
            }
        }
    }
}
