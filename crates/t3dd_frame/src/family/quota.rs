//! The state of the families in a world, and the parameter of their systems
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.16): node 1 opens the step of each family — its passes, its
//! cadence, the rule of the entities due, its quota and the share of each of its nodes — and
//! the plans and tasks of its systems read it through `StepQuota`. What does not change from
//! one step to the next is computed once: the budget in nanoseconds, the duration of a
//! sub-step and the share follow what they depend on, the target of « one step in n » moves by
//! a subtraction, and a family at a rate of its own keeps the instant it opens next.
//!
//! The share of a node whose system has a query is a window of the rows of its first query
//! (`docs/specs/P1-coeur-du-moteur/096-boucle-d-image-noeud-parallele/001-boucle-d-image-noeud-parallele.md`):
//! the state keeps a cursor per member of the family (`MemberLap`), the plan of the node narrows
//! the query to the share from the cursor, and node 1 alone moves the cursor, at the next step.
//! The node is then cut among the workers as any other: which rows are served follows the world
//! and the quota, never the cut nor the workers.

use core::cell::Cell;
use core::num::{NonZeroU32, NonZeroU64};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;
use t3dd_base::{MonotonicClock, Nanos, PERMILLE, Rate, SimInstant, TickIndex};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::AccessMode;
use t3dd_ecs::{
    AccessKey, EcsError, EntityHandle, NeedBuild, NeedPlan, ResourceKey, ResourceRead, RunCtx,
    SystemNeed, World,
};
use t3dd_settings::{SettingSetDecl, SettingValue};

use super::{
    FAMILY_BUDGET_DEFAULT_PERMILLE, FAMILY_BUDGET_PERMILLE, Families, FamilyCadence, FamilyPasses,
    SystemFamily,
};
use crate::clock::SimClock;
use crate::history::QuotaHistory;
use crate::settings::{FrameFamilyBudgets, FrameFamilySettings, read_copy};

/// Fixed (structure): the least quota of a step for each node of the family that plays in it,
/// one unit: every pass of a family moves on, and the duration of its units is measured again,
/// even when one unit alone costs more than its budget; past the budget by at most the nodes of
/// the family.
const LEAST_QUOTA: u32 = 1;

/// Fixed (format): why a system that takes `StepQuota` without being a member of a family is
/// refused when it is built; the error of the step that meets it says it whole.
const QUOTA_WANTS_A_FAMILY: &str = "it takes a `StepQuota`, which only a member of a family takes: declare the system in a family (family = \"…\"), or take the quota away";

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
/// the step is a multiple of n. The divisor is prepared once, when n is known; the target moves
/// by one subtraction from one step to the next, and is computed by a remainder only at the
/// first step of a lot that does not follow the step before. A row costs a multiplication and a
/// shift, never a division (the remainder by a constant, from a 64-bit inverse).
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

    /// The step after the one the rule was at: one subtraction.
    fn next_step(&mut self) {
        self.target = match self.target.checked_sub(1) {
            Some(target) => target,
            None => self.modulus.get() - 1,
        };
    }

    /// Whether the entity of index `index` is due at the step opened.
    #[inline]
    fn due(self, index: u32) -> bool {
        let low = self.inverse.wrapping_mul(u64::from(index));
        let rest = (u128::from(low) * u128::from(self.modulus.get())) >> 64;
        rest == u128::from(self.target)
    }
}

/// When a family at a rate of its own opens next: the index of its next instant, and that
/// instant in nanoseconds.
#[derive(Clone, Copy, Debug)]
struct RateOpening {
    rate: Rate,
    index: u64,
    at_ns: u64,
}

impl RateOpening {
    /// The first instant of `rate` after `start_ns`.
    fn after(rate: Rate, start_ns: u64) -> Self {
        let index = rate.index_at_ns(start_ns).saturating_add(1);
        Self::at(rate, index)
    }

    /// The instant `index` of `rate`; past the instants of a world when it does not fit.
    fn at(rate: Rate, index: u64) -> Self {
        Self {
            rate,
            index,
            at_ns: u64::try_from(rate.instant_ns(index)).unwrap_or(u64::MAX),
        }
    }

    /// Whether the step that ends at `end_ns` opens the family; the next opening moves past it,
    /// by one instant (one division) unless the rate crosses the step more than once.
    fn opens(&mut self, end_ns: u64) -> bool {
        if self.at_ns > end_ns {
            return false;
        }
        *self = Self::at(self.rate, self.index.saturating_add(1));
        if self.at_ns <= end_ns {
            *self = Self::after(self.rate, end_ns);
        }
        true
    }
}

/// What the nodes of a family report of a step, written by parallel nodes: kept alone on its
/// lines of cache (`CacheAligned`), so that two families never write the same line.
#[derive(Default)]
struct Reports {
    spent_ns: AtomicU64,
    served: AtomicU64,
}

/// Where a member of a family is among the rows of the first query of its system: the rank it
/// serves next, moved by node 1 alone, and the versions its laps began at. What its node
/// planned at the step before is written once per step, by the plan of its first pass.
#[derive(Debug, Default)]
struct MemberLap {
    /// The rank of the first row of the next window; below the rows of the query at its last
    /// plan.
    cursor: u32,
    /// The version of the run that began the lap under way; 0 until a run begins it.
    lap: u64,
    /// The version of the run that began the lap before; 0 during the first, which reads every
    /// change.
    lap_before: u64,
    /// The rows of the query at the last plan; 0 when nothing was planned since node 1 read it.
    rows: AtomicU32,
    /// The rows of the window at that plan.
    len: AtomicU32,
    /// The version of that run.
    version: AtomicU64,
    /// Whether its system is `predicted`: the steps a track goes back over play it again.
    #[cfg(feature = "rollback")]
    predicted: bool,
}

impl MemberLap {
    /// The plan of a run at `version` narrowed the query, of `rows` rows, to `len` of them from
    /// the cursor.
    fn planned(&self, rows: u32, len: u32, version: WorldVersion) {
        self.rows.store(rows, Ordering::Relaxed);
        self.len.store(len, Ordering::Relaxed);
        self.version.store(version.0, Ordering::Relaxed);
    }

    /// Node 1 moves the cursor past the window planned at the step before, `later` telling that
    /// the step it opens is after that one: past the last row, a lap begins. Nothing moves when
    /// no window was planned (a gate shut, a query without a row), nor at a step played again,
    /// which serves the same rows.
    fn advance(&mut self, later: bool) {
        let rows = core::mem::take(self.rows.get_mut());
        if !later {
            return;
        }
        let Some(at) = self.cursor.checked_rem(rows) else {
            return;
        };
        let version = *self.version.get_mut();
        if self.lap == 0 {
            self.lap = version;
        }
        // Below twice the rows: a window is one lap at most.
        let past = u64::from(at) + u64::from((*self.len.get_mut()).min(rows));
        let rows = u64::from(rows);
        let past = if past < rows {
            past
        } else {
            // Stopped at the last row, the lap begins at the next run, which gives its version.
            let begun = if past > rows { version } else { 0 };
            self.lap_before = core::mem::replace(&mut self.lap, begun);
            past - rows
        };
        self.cursor = u32::try_from(past).unwrap_or(0);
    }
}

/// A node of a family in the graph of the step: its rank, its pass, and the place of its system
/// among the members of the family in a pass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FamilyNode {
    pub(crate) rank: u32,
    pub(crate) pass: u32,
    pub(crate) member: u32,
    /// Whether its system is `predicted`.
    #[cfg(feature = "rollback")]
    pub(crate) predicted: bool,
}

/// The nodes of one family in the graph of the step, and how many systems it has in a pass.
/// Made when the step is assembled.
#[derive(Clone, Debug, Default)]
pub(crate) struct FamilyNodes {
    pub(crate) nodes: Vec<FamilyNode>,
    pub(crate) members: u32,
}

/// The place of a node of a family: the family, in the order of the declarations, the
/// node among the nodes of the family, `pass × members + member`, and its member.
#[derive(Clone, Copy, Debug)]
struct NodePlace {
    family: usize,
    slot: u32,
    member: u32,
}

/// The step of one family.
struct FamilyState {
    family: SystemFamily,
    members: u32,
    open: bool,
    passes: NonZeroU32,
    /// The passes, the budget or the nominal step changed: what follows them is computed again.
    stale: bool,
    /// The version of the copy of the setting `n` the passes were read from.
    passes_seen: Option<u64>,
    /// Its budget, in thousandths of the nominal step: the value of its key in the copy of
    /// `frame.family.*.budget_permille`, the default of its module without a copy.
    budget_permille: u32,
    budget_ns: u64,
    sub_step_ns: u64,
    quota: u32,
    active: u32,
    share: u32,
    extra: u32,
    due: Option<DueRule>,
    rate: Option<RateOpening>,
    mean_ns: f64,
    /// The quota a replay gives, taken in place of the one the regulator computes, until
    /// another value of it.
    imposed: Option<u32>,
    reports: CacheAligned<Reports>,
    /// The laps of its members, by their rank among them.
    laps: Box<[MemberLap]>,
}

impl FamilyState {
    /// The units of the node at place `slot` among the nodes of the family: the quota shared
    /// among the nodes of the passes of the step, the remainder to the first; none past them.
    #[inline]
    fn share_of(&self, slot: u32) -> u32 {
        if slot >= self.active {
            0
        } else {
            self.share + u32::from(slot < self.extra)
        }
    }

    /// The rows of the window of the member `member`, the same at each of its passes, so that a
    /// row served plays every pass of the step: its share at the last pass of the step, the
    /// least of its shares, one unit under the first at most.
    #[inline]
    fn rows_of(&self, member: u32) -> u32 {
        let last = self.passes.get() - 1;
        self.share_of(last.saturating_mul(self.members).saturating_add(member))
    }

    /// The step of `clock`, of `step_ns` nanoseconds, the step before it `consecutive` or not,
    /// `later` telling that it is after the last step opened.
    fn begin(
        &mut self,
        clock: SimClock,
        step_ns: u64,
        (consecutive, later): (bool, bool),
        weight: f64,
    ) {
        for lap in &mut self.laps {
            lap.advance(later);
        }
        let served = core::mem::take(self.reports.served.get_mut());
        let spent = core::mem::take(self.reports.spent_ns.get_mut());
        let mut quota_stale = self.stale;
        let active_before = self.active;
        if served > 0 {
            let sample = spent as f64 / served as f64;
            self.mean_ns = if self.mean_ns > 0.0 {
                self.mean_ns + weight * (sample - self.mean_ns)
            } else {
                sample
            };
            quota_stale = true;
        }
        if self.stale {
            self.budget_ns = u64::try_from(
                u128::from(step_ns) * u128::from(self.budget_permille) / u128::from(PERMILLE),
            )
            .unwrap_or(u64::MAX);
            self.sub_step_ns = step_ns / NonZeroU64::from(self.passes);
            self.active = self.members.saturating_mul(self.passes.get());
            self.stale = false;
        }
        if quota_stale || self.imposed.is_some_and(|imposed| imposed != self.quota) {
            // The quota a replay gives, as it was recorded; otherwise one unit at least for
            // each node that plays: a pass is never left out.
            let quota = self.imposed.unwrap_or_else(|| {
                next_quota(self.budget_ns, self.mean_ns)
                    .max(self.active.saturating_mul(LEAST_QUOTA))
            });
            // The share follows the quota and the nodes that play: a change of the passes
            // shares it again even when the quota stays.
            if quota != self.quota || self.active != active_before || served == 0 {
                self.quota = quota;
                if let (Some(share), Some(extra)) = (
                    quota.checked_div(self.active),
                    quota.checked_rem(self.active),
                ) {
                    self.share = share;
                    self.extra = extra;
                }
            }
        }
        if let Some(due) = self.due.as_mut() {
            if consecutive {
                due.next_step();
            } else {
                due.at_step(clock.tick);
            }
        }
        if let Some(rate) = self.rate.as_mut() {
            if !consecutive {
                *rate = RateOpening::after(rate.rate, clock.start.0);
            }
            self.open = rate.opens(clock.end.0);
        }
    }
}

/// The state of the families of a world, a resource written by node 1 at each step and read by
/// the plans and tasks of their systems.
pub struct FamilySteps {
    clock: MonotonicClock,
    tick: TickIndex,
    /// Whether a step was opened: `tick` is then the step before the next.
    opened: bool,
    step_ns: Option<u64>,
    weight: f64,
    /// The version of the copy of `frame.family.*` the weight was read from.
    weight_seen: Option<u64>,
    /// The version of the copy of `frame.family.*.budget_permille` the budgets were read from.
    budgets_seen: Option<u64>,
    /// The boundary the copies were last compared at; none before the first step, which
    /// compares them with what the binding read.
    compared_at: Option<WorldVersion>,
    families: Vec<FamilyState>,
    /// The place of the node of each rank of the graph that is in a family, made with the
    /// state: what the gate of a node reads, never a search.
    places: Vec<Option<NodePlace>>,
    /// The laps at each step of the window of a track that predicts.
    #[cfg(feature = "rollback")]
    kept: super::kept::KeptLaps,
}

#[cfg(feature = "rollback")]
impl FamilySteps {
    /// Keeps the laps of the last `steps` steps, from the next one opened, each place reserved now;
    /// none for 0. Off a step.
    pub(crate) fn keep_laps(&mut self, steps: usize) {
        let members = self.families.iter().map(|state| state.laps.len()).sum();
        self.kept = super::kept::KeptLaps::new(steps, members);
    }

    /// The steps whose laps are kept (`keep_laps`).
    pub(crate) fn laps_kept(&self) -> usize {
        self.kept.steps()
    }

    /// The world went back, and opens the step `next` again. A member whose system is `predicted`
    /// serves again what it served: its lap is the one of that step. Any other member is not played
    /// again over the steps undone: the window it served last is counted now, as the next step would
    /// have. No allocation.
    pub(crate) fn go_back(&mut self, next: TickIndex) {
        let mut kept = self.kept.at(next).iter();
        for lap in self.families.iter_mut().flat_map(|state| &mut state.laps) {
            let was = kept.next();
            match was.filter(|_| lap.predicted) {
                Some(was) => {
                    // Nothing it planned in a step undone moves it.
                    *lap.rows.get_mut() = 0;
                    (lap.cursor, lap.lap, lap.lap_before) = was.values();
                }
                None => lap.advance(true),
            }
        }
        // The step it opens follows none.
        self.opened = false;
    }
}

impl FamilySteps {
    /// The state of `families`, whose nodes in the graph are `nodes` (in the order of the
    /// families), measured on `clock`, its settings read in the copies of `world`. Off the
    /// frame, at the binding.
    pub(crate) fn new(
        families: &Families,
        nodes: &[FamilyNodes],
        clock: MonotonicClock,
        world: &World,
    ) -> Self {
        let len = nodes
            .iter()
            .flat_map(|of| &of.nodes)
            .map(|node| node.rank)
            .max()
            .and_then(|rank| usize::try_from(rank).ok())
            .map_or(0, |rank| rank.saturating_add(1));
        let mut places = vec![None; len];
        for (family, of) in nodes.iter().enumerate().take(families.len()) {
            for node in &of.nodes {
                let slot = node
                    .pass
                    .checked_mul(of.members)
                    .and_then(|first| first.checked_add(node.member));
                if let (Ok(rank), Some(slot)) = (usize::try_from(node.rank), slot)
                    && let Some(place) = places.get_mut(rank)
                {
                    *place = Some(NodePlace {
                        family,
                        slot,
                        member: node.member,
                    });
                }
            }
        }
        let mut steps = Self {
            clock,
            tick: TickIndex::default(),
            opened: false,
            step_ns: None,
            weight: FrameFamilySettings::default().quota_weight,
            weight_seen: None,
            budgets_seen: None,
            compared_at: None,
            families: families
                .iter()
                .zip(nodes)
                .map(|(family, nodes)| FamilyState {
                    family: family.clone(),
                    members: nodes.members,
                    open: true,
                    passes: family.cadence.pass_bound(),
                    stale: true,
                    passes_seen: None,
                    // Judged when the family was declared: never out of its range.
                    budget_permille: family
                        .default_budget_permille()
                        .unwrap_or(FAMILY_BUDGET_DEFAULT_PERMILLE),
                    budget_ns: 0,
                    sub_step_ns: 0,
                    quota: 0,
                    active: 0,
                    share: 0,
                    extra: 0,
                    due: match family.cadence {
                        FamilyCadence::OneIn(every) => Some(DueRule::of(every)),
                        FamilyCadence::EveryStep
                        | FamilyCadence::Rate(_)
                        | FamilyCadence::SubSteps(_) => None,
                    },
                    rate: match family.cadence {
                        // Computed at the first step, which follows no step.
                        FamilyCadence::Rate(rate) => Some(RateOpening {
                            rate,
                            index: 0,
                            at_ns: 0,
                        }),
                        FamilyCadence::EveryStep
                        | FamilyCadence::OneIn(_)
                        | FamilyCadence::SubSteps(_) => None,
                    },
                    mean_ns: 0.0,
                    imposed: None,
                    reports: CacheAligned::default(),
                    laps: (0..nodes.members).map(|_| MemberLap::default()).collect(),
                })
                .collect(),
            places,
            #[cfg(feature = "rollback")]
            kept: super::kept::KeptLaps::default(),
        };
        #[cfg(feature = "rollback")]
        for (state, nodes) in steps.families.iter_mut().zip(nodes) {
            for node in &nodes.nodes {
                let member = usize::try_from(node.member).unwrap_or(usize::MAX);
                if let Some(lap) = state.laps.get_mut(member) {
                    lap.predicted = node.predicted;
                }
            }
        }
        // The copies that exist already, read once here; the first step reads them again only
        // if they moved since.
        if let Some(version) = copy_version(world, FrameFamilySettings::DECL) {
            steps.weight_seen = Some(version);
            if let Some(weight) = read_weight(world) {
                steps.weight = weight;
            }
        }
        if let Some(version) = copy_version(world, FrameFamilyBudgets::DECL) {
            steps.budgets_seen = Some(version);
            for at in 0..steps.families.len() {
                steps.set_budget(at, read_budget(world, at));
            }
        }
        for at in 0..steps.families.len() {
            let Some(passes) = steps.families.get(at).and_then(|state| state.family.passes) else {
                continue;
            };
            let Some(version) = copy_version(world, passes.set) else {
                continue;
            };
            let value = read_copy(world, passes.set, passes.read);
            steps.set_passes(at, Some(value));
            if let Some(state) = steps.families.get_mut(at) {
                state.passes_seen = Some(version);
            }
        }
        steps
    }

    /// The place of the node of rank `rank`, when it is in a family.
    #[inline]
    fn place(&self, rank: usize) -> Option<NodePlace> {
        self.places.get(rank).copied().flatten()
    }

    /// The passes of the family at `at` read from its copy: `None` when the copy gave nothing.
    /// A value past the bound compiled, or a copy that could not be read, is said in the
    /// journal, each by its own message, and the passes before stay.
    fn set_passes(&mut self, at: usize, read: Option<Option<u32>>) {
        let Some(state) = self.families.get_mut(at) else {
            return;
        };
        let bound = state.family.cadence.pass_bound();
        match read {
            None => {}
            Some(None) => t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the passes of the family {} could not be read from the copy of its setting: the passes before stay",
                state.family.name.as_str()
            ),
            Some(Some(value)) => match NonZeroU32::new(value) {
                Some(passes) if passes <= bound => {
                    if passes != state.passes {
                        state.passes = passes;
                        state.stale = true;
                    }
                }
                _ => t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the passes of the family {}, {}, are out of the 1 to {} the step was compiled for: the passes before stay",
                    state.family.name.as_str(),
                    value,
                    bound.get()
                ),
            },
        }
    }

    /// The budget of the family at `at` read from its key: `None` when the copy gave nothing,
    /// the budget before staying. A value out of `FAMILY_BUDGET_PERMILLE`, which the registry
    /// never gives, is said in the journal and the budget before stays.
    fn set_budget(&mut self, at: usize, read: Option<u32>) {
        let (Some(state), Some(budget)) = (self.families.get_mut(at), read) else {
            return;
        };
        if !FAMILY_BUDGET_PERMILLE.contains(&budget) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the budget of the family {}, {} thousandths of a step, is out of its range: the budget before stays",
                state.family.name.as_str(),
                budget
            );
            return;
        }
        if budget != state.budget_permille {
            state.budget_permille = budget;
            state.stale = true;
        }
    }

    /// Opens the step of `clock`, of `step_ns` nanoseconds: for each family, what its nodes
    /// reported of the step before moves its mean duration per unit, then its quota, its
    /// cadence and its entities due follow, each computed again only when what it depends on
    /// changed.
    fn begin_step(&mut self, clock: SimClock, step_ns: u64) {
        let consecutive = self.opened && self.tick.0.checked_add(1) == Some(clock.tick.0);
        if self.step_ns != Some(step_ns) {
            self.step_ns = Some(step_ns);
            for state in &mut self.families {
                state.stale = true;
            }
        }
        let later = !self.opened || clock.tick > self.tick;
        self.tick = clock.tick;
        self.opened = true;
        let weight = self.weight;
        for state in &mut self.families {
            state.begin(clock, step_ns, (consecutive, later), weight);
        }
        #[cfg(feature = "rollback")]
        self.kept.note(
            clock.tick,
            self.families
                .iter()
                .flat_map(|state| &state.laps)
                .map(|lap| (lap.cursor, lap.lap, lap.lap_before)),
        );
    }

    /// The families of the graph of `world`; 0 where it holds none.
    pub(crate) fn count_in(world: &World) -> usize {
        world
            .resource::<Self>()
            .map_or(0, |steps| steps.families.len())
    }

    /// The budget of the family `name`, in thousandths of the nominal step.
    pub fn budget_permille(&self, name: &str) -> Option<u32> {
        Some(self.find(name)?.budget_permille)
    }

    /// The quota of the step of the family `name`: the units of all its nodes.
    pub fn quota(&self, name: &str) -> Option<u32> {
        Some(self.find(name)?.quota)
    }

    /// The passes of the step of the family `name`.
    pub fn passes(&self, name: &str) -> Option<u32> {
        Some(self.find(name)?.passes.get())
    }

    /// Whether the family `name` runs at the step opened.
    pub fn is_open(&self, name: &str) -> Option<bool> {
        Some(self.find(name)?.open)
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

/// What node 1 reads of the settings of the families: made with the graph, it finds the state of
/// the families by its key (`resource_mut_at`) and compares, at each step, the version of the
/// settings of the world with the boundary they were last compared at, under one borrow of that
/// state. Only when a copy changed since does it look at the copies it follows, reading again
/// those whose version differs from the one it read (then borrows the state once more per copy
/// read, off the steady state). No allocation.
pub(crate) struct FamilyReads {
    /// The key of the state of the families in the frozen types of the world.
    key: ResourceKey,
    passes: Vec<PassesRead>,
}

/// The reading of the setting `n` of one family of sub-steps.
struct PassesRead {
    family: usize,
    read: FamilyPasses,
}

impl FamilyReads {
    /// The readings of `families`, whose state is the resource of `key`.
    pub(crate) fn of(families: &Families, key: ResourceKey) -> Self {
        Self {
            key,
            passes: families
                .iter()
                .enumerate()
                .filter_map(|(family, declared)| {
                    Some(PassesRead {
                        family,
                        read: declared.passes?,
                    })
                })
                .collect(),
        }
    }

    /// Node 1 opens the step of `clock`, of `step_ns` nanoseconds, in `world`, whose boundary
    /// was at `boundary` (its version before the step opened, after step 1c): nothing changed
    /// since the last comparison, the state is borrowed once and the step opens; otherwise each
    /// copy followed whose version differs from the one read is read again, and the comparison
    /// moves to this boundary. A copy changed after it is changed at a version past it, the
    /// step being open. The quota of each family of the step opened noted in `quotas`, the
    /// history of the quotas, when the track keeps one: in the same borrow. No allocation.
    pub(crate) fn open(
        &self,
        world: &mut World,
        (clock, step_ns): (SimClock, u64),
        boundary: WorldVersion,
        quotas: Option<&mut QuotaHistory>,
    ) {
        let changed_at = world.settings_changed_at();
        let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key) else {
            return;
        };
        if steps.compared_at.is_some_and(|at| changed_at <= at) {
            steps.begin_step(clock, step_ns);
            note_quotas(&steps, clock.tick, quotas);
            return;
        }
        steps.compared_at = Some(boundary);
        drop(steps);
        self.read_moved(world);
        if let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key) {
            steps.begin_step(clock, step_ns);
            note_quotas(&steps, clock.tick, quotas);
        }
    }

    /// A replay gives the family of rank `family` the quota `quota`, from the step node 1 opens
    /// next: taken in place of the one its regulator computes, until another value of it; none
    /// gives the family back to its regulator. A rank past the families of the graph changes
    /// nothing. No allocation.
    pub(crate) fn impose(&self, world: &mut World, family: usize, quota: Option<u32>) {
        if let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key)
            && let Some(state) = steps.families.get_mut(family)
        {
            // Given back, the regulator computes the quota again at the next step it opens.
            if quota.is_none() && state.imposed.is_some() {
                state.stale = true;
            }
            state.imposed = quota;
        }
    }

    /// Reads again the copies followed whose version differs from the one the state read.
    fn read_moved(&self, world: &mut World) {
        let seen = |world: &World, of: &dyn Fn(&FamilySteps) -> Option<u64>| {
            world
                .resource_at::<FamilySteps>(self.key)
                .ok()
                .map(|steps| of(&steps))
        };
        if let Some(now) = copy_version(world, FrameFamilySettings::DECL)
            && seen(world, &|steps| steps.weight_seen) != Some(Some(now))
        {
            let weight = read_weight(world);
            if let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key) {
                steps.weight_seen = Some(now);
                if let Some(weight) = weight {
                    steps.weight = weight;
                }
            }
        }
        if let Some(now) = copy_version(world, FrameFamilyBudgets::DECL)
            && seen(world, &|steps| steps.budgets_seen) != Some(Some(now))
        {
            let families = world
                .resource_at::<FamilySteps>(self.key)
                .map_or(0, |steps| steps.families.len());
            for at in 0..families {
                let budget = read_budget(world, at);
                if let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key) {
                    steps.set_budget(at, budget);
                }
            }
            if let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key) {
                steps.budgets_seen = Some(now);
            }
        }
        for passes in &self.passes {
            let Some(now) = copy_version(world, passes.read.set) else {
                continue;
            };
            let read = seen(world, &|steps| {
                steps
                    .families
                    .get(passes.family)
                    .and_then(|state| state.passes_seen)
            });
            if read == Some(Some(now)) {
                continue;
            }
            let value = read_copy(world, passes.read.set, passes.read.read);
            if let Ok(mut steps) = world.resource_mut_at::<FamilySteps>(self.key) {
                steps.set_passes(passes.family, Some(value));
                if let Some(state) = steps.families.get_mut(passes.family) {
                    state.passes_seen = Some(now);
                }
            }
        }
    }
}

/// The version of the copy of `set` in `world`; `None` when the world has no copy of it.
fn copy_version(world: &World, set: &'static SettingSetDecl) -> Option<u64> {
    world
        .settings_version(set)
        .ok()
        .flatten()
        .map(|version| version.0)
}

/// `frame.family.quota_weight` in the copy of `world`.
fn read_weight(world: &World) -> Option<f64> {
    read_copy(world, FrameFamilySettings::DECL, |copy| {
        match copy.read(FrameFamilySettings::QUOTA_WEIGHT.field) {
            SettingValue::Float(weight) => Some(weight),
            _ => None,
        }
    })
}

/// The budget of the family at `at` in the copy of `world`: the value of its key, whose rank is
/// the place of the family in the order of the declarations, the order the host gives the keys
/// of `frame_families` in at the freeze.
fn read_budget(world: &World, at: usize) -> Option<u32> {
    read_copy(world, FrameFamilyBudgets::DECL, |copy| {
        match copy.read_keyed(FrameFamilyBudgets::BUDGET_PERMILLE.field, at) {
            SettingValue::Unsigned(budget) => u32::try_from(budget).ok(),
            _ => None,
        }
    })
}

/// What the parameter `StepQuota` keeps of its node: its pass and its rank, by which the state
/// of the families gives its place.
pub struct QuotaNeed {
    pass: u32,
    rank: usize,
    /// The key of the state of the families, found when the system is built: the gate and the
    /// tasks read it by its key, never by a search.
    key: ResourceKey,
    /// The rows of the window the last plan gave the first query of the system; `None` when it
    /// was not narrowed.
    narrowed: Option<u32>,
}

impl QuotaNeed {
    /// What `read` answers of the step of its family at `plan`, given whether the family is on
    /// its cadence and its next opening, when its node plays this step: within the passes of
    /// the step, with a share of the quota. `None` past them, or without the state of its
    /// family. A few reads, no allocation.
    fn playing<R>(
        &self,
        plan: &NeedPlan<'_>,
        read: impl FnOnce(bool, Option<RateOpening>) -> R,
    ) -> Option<R> {
        let steps = plan
            .share()
            .resource_read_at::<FamilySteps>(self.key)
            .ok()?;
        let place = steps.place(self.rank)?;
        let step = steps.families.get(place.family)?;
        (self.pass < step.passes.get() && step.share_of(place.slot) > 0)
            .then(|| read(step.open, step.rate))
    }

    /// Whether its node may run at `plan`: on the cadence of its family, within the passes of
    /// the step, with a share of the quota. Shut without the state of its family.
    fn gate(&self, plan: &NeedPlan<'_>) -> bool {
        self.playing(plan, |open, _| open).unwrap_or(false)
    }

    /// The window of the rows of the first query of its system at `plan`, told to the lap of its
    /// member by the first pass, for node 1 to move the cursor; `None` for a node that may not be
    /// narrowed, and in a family of « one step in n », whose entities due are anywhere among the
    /// rows. A few reads, no allocation.
    fn window(&self, plan: &NeedPlan<'_>) -> Result<Option<RowsShare>, EcsError> {
        let Some(rows) = plan.rows() else {
            return Ok(None);
        };
        let steps = plan.share().resource_read_at::<FamilySteps>(self.key)?;
        let place = steps.place(self.rank).ok_or(EcsError::UnknownType)?;
        let family = steps
            .families
            .get(place.family)
            .ok_or(EcsError::UnknownType)?;
        if family.due.is_some() {
            return Ok(None);
        }
        let lap = usize::try_from(place.member)
            .ok()
            .and_then(|member| family.laps.get(member))
            .ok_or(EcsError::UnknownType)?;
        let len = family.rows_of(place.member);
        if self.pass == 0 {
            lap.planned(rows, len, plan.version());
        }
        Ok(Some(RowsShare {
            start: lap.cursor,
            len,
            since: WorldVersion(lap.lap_before),
        }))
    }

    /// When its node, shut off the cadence of its family alone, reopens: the next instant of
    /// the rate of the family, which the step that ends at or after it opens (`RateOpening`),
    /// read as it is. `None` open, past the passes of the step, without a share of the quota,
    /// or for a family without a rate of its own.
    fn reopens_at(&self, plan: &NeedPlan<'_>) -> Option<SimInstant> {
        self.playing(plan, |open, rate| {
            rate.filter(|_| !open).map(|rate| SimInstant(rate.at_ns))
        })
        .flatten()
    }
}

/// The window of rows of one run of a member of a family.
#[derive(Clone, Copy)]
struct RowsShare {
    start: u32,
    len: u32,
    since: WorldVersion,
}

/// The parameter of a system of a family: the units its node may serve at this step, the
/// entities due, the passes and the duration of a sub-step, and where it reports what it
/// served. Its gate shuts the node off the rate of the family, past the passes of the step,
/// and when its share of the quota is nothing.
///
/// A system with a query is given its share as a window of the rows of its first query, from
/// where the step before stopped: it serves every row its walk gives it, and never counts them
/// against `units`, since its node is cut into tasks that each walk a part of the window. The
/// rows served are the same on every machine. Three systems are given no window: one of a family
/// of « one step in n », whose walk gives every row (`is_due` keeps those of the step); one
/// without a query; and one `predicted`, which runs as one task and serves `units` rows from a
/// cursor its module keeps in a resource `predicted`.
pub struct StepQuota<'w> {
    steps: ResourceRead<'w, FamilySteps>,
    at: usize,
    slot: u32,
    narrowed: Option<u32>,
    pass: u32,
    due: Option<DueRule>,
    since: Cell<Nanos>,
}

impl StepQuota<'_> {
    /// The step of the family.
    #[inline]
    fn state(&self) -> Option<&FamilyState> {
        self.steps.families.get(self.at)
    }

    /// The units the node may serve at this step, all its tasks together: its share of the quota
    /// of the family, or the length asked of its window when its query is narrowed, which may be
    /// more than the rows there are; what is left waits for the next step.
    pub fn units(&self) -> u32 {
        self.narrowed
            .unwrap_or_else(|| self.state().map_or(0, |state| state.share_of(self.slot)))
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

    /// The task served `units` more units since it was given the parameter, or since its last
    /// report; those of every task of the node are added, and so are their durations: what the
    /// next quota of the family is computed from. Each report counts the time since the one
    /// before, so that a task may report piece by piece.
    pub fn served(&self, units: u32) {
        let now = self.steps.clock.now();
        let elapsed = now.0.saturating_sub(self.since.replace(now).0);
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
        // Outside a family first: said as such even in a world without the resources of a step.
        if need.family().is_none() {
            return Err(EcsError::DeclarationRefused {
                ty: need.system(),
                reason: QUOTA_WANTS_A_FAMILY,
            });
        }
        let key = need
            .types()
            .resources()
            .key_of::<FamilySteps>()
            .ok_or(EcsError::UnknownType)?;
        let rank = usize::try_from(need.rank().0).map_err(|_| EcsError::UnknownType)?;
        need.accesses()
            .push(AccessKey::Resource(key), AccessMode::Read);
        need.accesses().changes_every_step();
        // The share is a window of the rows of the first query, given at the plan: the tasks of
        // the node each walk their part of it, whatever the cut.
        need.want_row_laps();
        Ok(QuotaNeed {
            pass: need.pass(),
            rank,
            key,
            narrowed: None,
        })
    }

    fn plan_rows(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        state.narrowed = None;
        let Some(share) = state.window(plan)? else {
            return Ok(());
        };
        plan.narrow_rows(u64::from(share.start), share.len)?;
        // A row was last served in the lap before: its changes since are those of that lap on.
        if plan.filters_changes() {
            plan.read_changes_since(share.since);
        }
        state.narrowed = Some(share.len);
        Ok(())
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        state.gate(plan)
    }

    fn reopens_at(state: &Self::State, plan: &NeedPlan<'_>) -> Option<SimInstant> {
        state.reopens_at(plan)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let steps = ctx.share().resource_read_at::<FamilySteps>(state.key)?;
        let place = steps.place(state.rank).ok_or(EcsError::UnknownType)?;
        let due = steps.families.get(place.family).and_then(|step| step.due);
        let since = Cell::new(steps.clock.now());
        Ok(StepQuota {
            steps,
            at: place.family,
            slot: place.slot,
            narrowed: state.narrowed,
            pass: state.pass,
            due,
            since,
        })
    }
}

/// The quota of each family of the step opened, by its rank, noted in `quotas` at `tick`: a
/// quota is written there only when it changes.
fn note_quotas(steps: &FamilySteps, tick: TickIndex, quotas: Option<&mut QuotaHistory>) {
    if let Some(quotas) = quotas {
        quotas.open(tick);
        for (rank, state) in steps.families.iter().enumerate() {
            quotas.note(tick, rank, state.quota);
        }
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;
    use t3dd_base::test_support::Outcome;

    use t3dd_base::{MonotonicClock, NameKey, Rate, TickIndex};
    use t3dd_ecs::system;

    use super::{
        Cell, DueRule, FamilyNode, FamilyNodes, FamilySteps, LEAST_QUOTA, MemberLap, Nanos,
        Ordering, RateOpening, WorldVersion, next_quota,
    };

    use crate::clock::{SimClock, SimInstant};
    use crate::family::{Families, FamilyCadence, StepQuota};
    use crate::step::tests::world;
    use crate::step::{StepSystem, StepTarget, StepTemplate};
    use crate::test_support::declare_test_family;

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

    /// The nodes of a family of `members` systems and `passes` passes, from rank `first`, pass
    /// by pass.
    fn layout(first: u32, members: u32, passes: u32) -> FamilyNodes {
        let mut nodes = Vec::new();
        for pass in 0..passes {
            for member in 0..members {
                nodes.push(FamilyNode {
                    rank: first + pass * members + member,
                    pass,
                    member,
                    #[cfg(feature = "rollback")]
                    predicted: true,
                });
            }
        }
        FamilyNodes { nodes, members }
    }

    /// One family `name` of `cadence`.
    fn one(name: &str, cadence: FamilyCadence) -> Outcome<Families> {
        let mut families = Families::new();
        declare_test_family(
            &mut families,
            t3dd_base::ModuleName("frame_test"),
            NameKey::new(name)?,
            cadence,
            None,
        )?;
        Ok(families)
    }

    /// Reports `units` units served in `spent_ns` nanoseconds for the family at 0.
    fn report(steps: &mut FamilySteps, units: u64, spent_ns: u64) {
        if let Some(state) = steps.families.first_mut() {
            *state.reports.served.get_mut() = units;
            *state.reports.spent_ns.get_mut() = spent_ns;
        }
    }

    /// The shares of the nodes of `ranks` in the family at 0, by their places.
    fn shares_by_rank(steps: &FamilySteps, ranks: impl IntoIterator<Item = usize>) -> Vec<u32> {
        ranks
            .into_iter()
            .map(|rank| {
                steps.place(rank).map_or(0, |place| {
                    steps
                        .families
                        .first()
                        .map_or(0, |state| state.share_of(place.slot))
                })
            })
            .collect()
    }

    #[test]
    fn the_quota_is_shared_in_the_order_of_the_ranks() -> Outcome {
        let families = one(
            "physics_solve",
            FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(2)),
        )?;
        // Two systems, three passes: six nodes.
        let nodes = [layout(3, 2, 3)];
        let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start(), &world(0)?);
        steps.begin_step(clock(0), STEP_NS);
        let state = steps.families.first().ok_or("the family")?;
        // The least quota, before any measure: one unit for each of the six nodes, none past
        // them.
        assert_eq!(state.quota, 6 * LEAST_QUOTA);
        let shares: Vec<u32> = (0..7).map(|slot| state.share_of(slot)).collect();
        assert_eq!(shares, vec![1, 1, 1, 1, 1, 1, 0]);
        // Units of 10 µs reported: the budget of a tenth of the step, 833 333 ns, holds 83
        // units, 13 for each of the six nodes, and the remainder of five, one each, to the
        // first five in the order of their ranks.
        report(&mut steps, 10, 100_000);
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
    fn the_cursor_moves_past_what_was_planned_only() {
        let mut lap = MemberLap::default();
        let seen = |lap: &MemberLap| (lap.cursor, lap.lap_before, lap.lap);
        // Nothing planned: the gate was shut, or the query had no row.
        lap.advance(true);
        lap.planned(0, 4, WorldVersion(1));
        lap.advance(true);
        assert_eq!(seen(&lap), (0, 0, 0));
        // The first lap reads every change; the plan of a step played again moves nothing.
        lap.planned(10, 6, WorldVersion(2));
        lap.advance(false);
        assert_eq!(seen(&lap), (0, 0, 0));
        lap.planned(10, 6, WorldVersion(3));
        lap.advance(true);
        assert_eq!(seen(&lap), (6, 0, 3));
        // Past the last row, the run that crossed it began a lap.
        lap.planned(10, 6, WorldVersion(4));
        lap.advance(true);
        assert_eq!(seen(&lap), (2, 3, 4));
        // Fewer rows: the cursor reduced as the window was. Stopped at the last row, the next
        // run begins the lap.
        lap.planned(2, 1, WorldVersion(5));
        lap.advance(true);
        assert_eq!(seen(&lap), (1, 3, 4));
        lap.planned(2, 1, WorldVersion(6));
        lap.advance(true);
        assert_eq!(seen(&lap), (0, 4, 0));
        lap.planned(2, 1, WorldVersion(7));
        lap.advance(true);
        assert_eq!(seen(&lap), (1, 4, 7));
        // A window of every row is a lap by itself.
        lap.planned(3, 9, WorldVersion(8));
        lap.advance(true);
        assert_eq!(seen(&lap), (1, 7, 8));
    }

    #[test]
    fn changed_passes_redo_the_share() -> Outcome {
        let families = one(
            "physics_solve",
            FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(2)),
        )?;
        // Two systems, three passes compiled.
        let nodes = [layout(3, 2, 3)];
        let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start(), &world(0)?);
        // The same report at each step: the quota stays at 83 units.
        report(&mut steps, 10, 100_000);
        steps.begin_step(clock(0), STEP_NS);
        report(&mut steps, 10, 100_000);
        steps.begin_step(clock(1), STEP_NS);
        assert_eq!(shares_by_rank(&steps, 3..9).iter().sum::<u32>(), 83);
        // n lowered to 2 after the share was made: the four nodes left share the whole quota.
        steps.set_passes(0, Some(Some(2)));
        report(&mut steps, 10, 100_000);
        steps.begin_step(clock(2), STEP_NS);
        assert_eq!(shares_by_rank(&steps, 3..9), vec![21, 21, 21, 20, 0, 0]);
        // n raised back to 3: the six nodes share it, never more.
        steps.set_passes(0, Some(Some(3)));
        report(&mut steps, 10, 100_000);
        steps.begin_step(clock(3), STEP_NS);
        assert_eq!(shares_by_rank(&steps, 3..9), vec![14, 14, 14, 14, 14, 13]);
        Ok(())
    }

    #[test]
    fn lowered_passes_share_every_pass() -> Outcome {
        let families = one(
            "physics_solve",
            FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(2)),
        )?;
        // Two systems, three passes compiled; the setting lowers n to 2.
        let nodes = [layout(3, 2, 3)];
        let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start(), &world(0)?);
        steps.set_passes(0, Some(Some(2)));
        report(&mut steps, 10, 100_000);
        steps.begin_step(clock(0), STEP_NS);
        let shares = shares_by_rank(&steps, 3..9);
        // The four nodes of the passes 0 and 1 share the whole quota; those of the pass 2
        // nothing.
        assert_eq!(shares, vec![21, 21, 21, 20, 0, 0]);
        assert_eq!(shares.iter().sum::<u32>(), 83);
        Ok(())
    }

    #[test]
    fn quota_weight_moves_the_mean() -> Outcome {
        let families = one("crowd", FamilyCadence::EveryStep)?;
        let nodes = [layout(2, 1, 1)];
        let probe = world(0)?;
        let mean_after = |weight: f64| -> Outcome<f64> {
            let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start(), &probe);
            steps.weight = weight;
            // A first measure of 1 000 ns a unit, then one of 3 000 ns.
            report(&mut steps, 10, 10_000);
            steps.begin_step(clock(0), STEP_NS);
            report(&mut steps, 10, 30_000);
            steps.begin_step(clock(1), STEP_NS);
            Ok(steps.mean_ns("crowd").ok_or("the mean")?)
        };
        // The weight of the new measure: 1 000 + w × (3 000 − 1 000).
        assert_eq!(mean_after(0.125)?, 1_250.0);
        assert_eq!(mean_after(0.5)?, 2_000.0);
        Ok(())
    }

    #[test]
    fn the_tasks_of_a_node_add_their_units_and_their_time() -> Outcome {
        let families = one("crowd", FamilyCadence::EveryStep)?;
        let clock_of_tasks = MonotonicClock::start();
        let mut world = world(0)?;
        let steps = FamilySteps::new(&families, &[layout(2, 1, 1)], clock_of_tasks, &world);
        world.insert_resource(steps)?;
        // Two tasks of the node, both begun at the origin of the clock: each lasted at least
        // until now.
        let least = clock_of_tasks.now().0;
        assert!(least > 0);
        for units in [3, 4] {
            let task = StepQuota {
                steps: world.resource::<FamilySteps>()?,
                at: 0,
                slot: 0,
                narrowed: None,
                pass: 0,
                due: None,
                since: Cell::new(Nanos(0)),
            };
            task.served(units);
        }
        let steps = world.resource::<FamilySteps>()?;
        let reports = &steps.families.first().ok_or("the family")?.reports;
        assert_eq!(reports.served.load(Ordering::Relaxed), 7);
        assert!(reports.spent_ns.load(Ordering::Relaxed) >= 2 * least);
        Ok(())
    }

    #[test]
    fn entities_are_due_one_step_in_n() {
        let moduli = [1_u32, 3, 4, 7, 1_000, 1 << 31, 4_294_967_291, u32::MAX];
        for modulus in moduli {
            let Some(every) = NonZeroU32::new(modulus) else {
                continue;
            };
            let mut rule = DueRule::of(every);
            for tick in [0_u64, 1, 5, 1_234_567, 1 << 63, u64::MAX] {
                rule.at_step(TickIndex(tick));
                for index in (0..2_000_u32).chain([1 << 31, u32::MAX - 3, u32::MAX - 1, u32::MAX]) {
                    let expected =
                        (u128::from(index) + u128::from(tick)) % u128::from(modulus) == 0;
                    assert_eq!(rule.due(index), expected, "{index} at {tick} mod {modulus}");
                }
            }
        }
    }

    #[test]
    fn due_target_follows_consecutive_steps() {
        for modulus in [1_u32, 2, 4, 7, 1_000] {
            let Some(every) = NonZeroU32::new(modulus) else {
                continue;
            };
            let mut moved = DueRule::of(every);
            moved.at_step(TickIndex(5));
            for tick in 6..6 + 3 * u64::from(modulus) {
                moved.next_step();
                let mut computed = DueRule::of(every);
                computed.at_step(TickIndex(tick));
                assert_eq!(moved.target, computed.target, "{tick} mod {modulus}");
            }
        }
    }

    #[test]
    fn rate_family_opens_at_its_cadence() -> Outcome {
        // A family at 10 openings a second, over steps of 120 a second: open at the steps that
        // hold an instant of its rate, the first of each twelve.
        let rate = Rate::whole(10);
        let families = one("crowd", FamilyCadence::Rate(rate))?;
        let nodes = [layout(2, 1, 1)];
        let mut steps = FamilySteps::new(&families, &nodes, MonotonicClock::start(), &world(0)?);
        let mut opened = Vec::new();
        let mut expected = Vec::new();
        for tick in (0..40).chain(100..130) {
            steps.begin_step(clock(tick), STEP_NS);
            if steps.is_open("crowd") == Some(true) {
                opened.push(tick);
            }
            let at = clock(tick);
            if rate.index_at_ns(at.end.0) > rate.index_at_ns(at.start.0) {
                expected.push(tick);
            }
        }
        assert_eq!(opened, expected);
        assert!(!opened.is_empty());
        let mut opening = RateOpening::after(rate, 0);
        assert!(!opening.opens(STEP_NS));
        Ok(())
    }

    /// A member of the family of one pass of the tests.
    #[system(module = "frame_test", family = "frame_test_single")]
    fn single_a(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    /// A member of the family of one pass of the tests.
    #[system(module = "frame_test", family = "frame_test_single")]
    fn single_b(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    /// A member of the family of one pass of the tests.
    #[system(module = "frame_test", family = "frame_test_single")]
    fn single_c(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    #[test]
    fn single_pass_family_shares_its_quota_among_its_members() -> Outcome {
        let systems = [&SINGLE_A, &SINGLE_B, &SINGLE_C].map(StepSystem::core);
        let probe = world(0)?;
        let families = one("frame_test_single", FamilyCadence::EveryStep)?;
        let graph = StepTemplate::ordinary()
            .with_families(families.clone())
            .assemble(&StepTarget::of(&probe), &systems)?;
        let of = graph.layout().first().ok_or("the family")?;
        // Three members, each its own place in the one pass.
        assert_eq!(of.members, 3);
        let members: Vec<u32> = of.nodes.iter().map(|node| node.member).collect();
        assert_eq!(members, vec![0, 1, 2]);
        let mut steps =
            FamilySteps::new(&families, graph.layout(), MonotonicClock::start(), &probe);
        steps.begin_step(clock(0), STEP_NS);
        // Units of 10 µs reported: the budget of a tenth of the step holds 83 units, which three
        // places share as 28, 28 and 27; three members at one place would take 28 each.
        report(&mut steps, 10, 100_000);
        steps.begin_step(clock(1), STEP_NS);
        let quota = steps.quota("frame_test_single").ok_or("the quota")?;
        assert_eq!(quota, 83);
        let ranks = of
            .nodes
            .iter()
            .filter_map(|node| usize::try_from(node.rank).ok());
        let shares = shares_by_rank(&steps, ranks);
        assert_eq!(shares, vec![28, 28, 27]);
        assert_eq!(shares.iter().sum::<u32>(), quota);
        Ok(())
    }

    /// A system that takes the quota without being a member of a family.
    #[system(module = "frame_test")]
    fn lonely(quota: StepQuota<'_>) {
        quota.served(quota.units());
    }

    #[test]
    fn quota_outside_a_family_says_why_at_assembly() -> Outcome {
        let probe = world(0)?;
        let systems = [StepSystem::core(&LONELY)];
        let refused = StepTemplate::ordinary().assemble(&StepTarget::of(&probe), &systems);
        let Err(error) = refused else {
            return Err("a quota outside a family is refused".into());
        };
        // The author of the game reads the system and why, not a code alone.
        assert_eq!(error.code, t3dd_ecs::codes::DECLARATION_REFUSED);
        let text = error.to_string();
        assert!(
            text.contains("frame_test.lonely") && text.contains("only a member of a family"),
            "{text}"
        );
        // The reason carries its remedy, the hint of every refusal of a declaration sends to it.
        assert!(
            text.contains(
                "declare the system in a family (family = \"…\"), or take the quota away"
            ),
            "{text}"
        );
        assert_eq!(
            error.message.template().hint,
            Some("the reason says what to change"),
            "{text}"
        );
        Ok(())
    }
}
