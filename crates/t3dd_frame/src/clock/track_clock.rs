//! The clock of a track: its rate anchor and its real anchor, its clock mode and step mode,
//! catching up and dropping time, and the plan of each lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.3,
//! §3.6, §3.16). Kept by the conductor; a lot carries only its plan.

use core::num::NonZeroU32;

use t3dd_base::{NS_PER_SECOND, NanoDuration, Nanos, Rate, TickIndex};

use super::anchor::{RateAnchor, SimInstant, SimStep, nearest_quotient, tick_at, tick_start};
use super::catchup::{CatchupLimits, DropCause, DropTotals, LotPlan, TimeDropped};
use super::real::{RealAnchor, SimSpeed};
use crate::settings::FrameLockstepSettings;

/// How a track's steps become due: `frame.clock_mode`, a choice named by its variants in
/// `snake_case` (`realtime`, `as_fast_as_possible`, `lockstep`, `external`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
)]
#[reflect(name = "frame.clock_mode_choice")]
#[setting_choice(table, read, wide, crate)]
pub enum ClockMode {
    /// Each step is due at the start of its interval in real time, at the track's speed.
    Realtime,
    /// Each step starts as soon as the one before has finished: replay, tests, benches.
    AsFastAsPossible,
    /// Frame by frame: a fixed count of steps per image, the next image after the last has
    /// ended; nothing skipped, caught up nor dropped, and an output that is a pure function
    /// of the image number (§3.16).
    Lockstep,
    /// Driven from outside: the steps are due when the beats of an external source say so
    /// (§3.16).
    External,
}

/// How long a step lasts: `frame.sim.step_mode`.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
)]
#[reflect(name = "frame.step_mode_choice")]
#[setting_choice(table, read, wide, crate)]
pub enum StepMode {
    /// Every step lasts the nominal step of the rate; a replay records only commands and
    /// inputs.
    Fixed,
    /// One step per image, lasting the real time elapsed at the track's speed, within
    /// `VariableBounds`; a replay records each duration.
    Variable,
}

/// The bounds of a variable step, in nominal steps. Its divisor is never zero, by its type:
///
/// ```compile_fail,E0308
/// let bounds = t3dd_frame::clock::VariableBounds {
///     min_step_fraction: 0,
///     max_step_ticks: 8,
/// };
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct VariableBounds {
    /// A step lasts at least the nominal step divided by this:
    /// `frame.sim.variable.min_step_fraction`.
    pub min_step_fraction: NonZeroU32,
    /// A step lasts at most this many nominal steps: `frame.sim.variable.max_step_ticks`.
    pub max_step_ticks: u32,
}

/// What a track's clock reads of its settings, as they run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClockSettings {
    /// `frame.clock_mode`.
    pub mode: ClockMode,
    /// `frame.time_scale`.
    pub speed: SimSpeed,
    /// The bounds of catching up.
    pub limits: CatchupLimits,
    /// The bounds of a variable step.
    pub variable: VariableBounds,
    /// The steps per image in lockstep: `frame.lockstep.substeps`.
    pub lockstep_substeps: u32,
}

/// When the next step of a track is due: what the conductor sleeps until.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Due {
    /// At this real instant.
    At(Nanos),
    /// At once.
    Now,
    /// With the next image: lockstep, and a variable step.
    NextImage,
    /// At the next beat of the external source.
    NextBeat,
}

/// The first beat counted after the clock was last anchored: the instant the step due at
/// it starts at, kept so that no wake computes it again, and that beat's index.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct BeatOrigin {
    sim: SimInstant,
    beat: u64,
}

/// The beats of an external source, as the track has seen them. Counted, never timed: the
/// step due at beat `b` follows from `b` and the source's rate, so the track follows the
/// source without drift.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct ExternalBeats {
    source: Rate,
    origin: Option<BeatOrigin>,
    /// The rank of the last beat, counted by the track: beats the source's own numbers say were
    /// missed are counted in it, and a number that goes back never lowers it.
    last: u64,
    /// The image number the last beat stands at in the source's own count: the number it gave,
    /// or, for a beat without one, the number after the beat before. `None` until the source
    /// gives one.
    number: Option<u64>,
    /// What the rounding up of the time dropped counted past it, in parts of a nanosecond over the
    /// numerator of the source's rate: taken from the next drop, so that the sum of the drops
    /// never drifts from the time of the source.
    drop_over: u32,
    /// The simulated instant the last beat reached, and the last step due at it under the
    /// rate anchor: kept at a fixed step, computed by `refresh` once after a burst of beats
    /// (`TrackClock::settle_beats`) and when time is dropped in the external mode
    /// (`TrackClock::drop_lag`), never at a wake of the conductor. Nobody reads them at a
    /// variable step, and nothing computes them there: a new anchor, which every change of
    /// the step mode sets, empties them.
    reached: Option<SimInstant>,
    last_due: Option<TickIndex>,
    /// Beats were recorded since `reached` and `last_due` were computed: a reader computes
    /// them itself until the burst is settled.
    unsettled: bool,
}

#[cfg(test)]
thread_local! {
    /// The times this thread computed the instant the last beat of a source reached: what a
    /// test counts.
    static REACHED_COMPUTED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

impl ExternalBeats {
    /// The beats of `source`, none seen yet.
    fn new(source: Rate) -> Self {
        Self {
            source,
            origin: None,
            last: 0,
            number: None,
            drop_over: 0,
            reached: None,
            last_due: None,
            unsettled: false,
        }
    }

    /// The simulated instant the last beat has reached, if a beat came since the clock was
    /// anchored: the origin's start plus the beats since, at the source's rate. That span is
    /// rounded up to the nanosecond: the starts of the steps are rounded down from the
    /// origin's, so a span rounded down too could fall a nanosecond short of a step due at
    /// that beat (one step per beat at the track's own rate, wherever the origin lies).
    fn reached_now(&self) -> Option<SimInstant> {
        let origin = self.origin?;
        #[cfg(test)]
        REACHED_COMPUTED.with(|computed| computed.set(computed.get() + 1));
        let since = self.last.saturating_sub(origin.beat);
        let source = self.source;
        let floor = source.instant_ns(since);
        // Exact: `floor × num` is at most the parts. One more nanosecond when the span is not
        // whole.
        let whole = floor * u128::from(source.num()) == self.parts_since(origin);
        let span = floor + u128::from(!whole);
        Some(SimInstant(
            u64::try_from(u128::from(origin.sim.0) + span).unwrap_or(u64::MAX),
        ))
    }

    /// Whether the last beat reached `at`, as `reached_now` rounds it: one comparison, without its
    /// division. False before the first beat.
    fn reach(&self, at: SimInstant) -> bool {
        let Some(origin) = self.origin else {
            return false;
        };
        let Some(before) = at.0.saturating_sub(origin.sim.0).checked_sub(1) else {
            return true;
        };
        // A span rounded up reaches a whole count when it passes the one before.
        self.parts_since(origin) > u128::from(before) * u128::from(self.source.num())
    }

    /// The time from `origin` to the last beat, in parts of a nanosecond over the numerator of the
    /// source's rate: whole, below 2¹²⁶ (`since < 2⁶⁴`, `10⁹ < 2³⁰`, `den < 2³²`).
    #[inline]
    fn parts_since(&self, origin: BeatOrigin) -> u128 {
        u128::from(self.last.saturating_sub(origin.beat))
            * u128::from(NS_PER_SECOND)
            * u128::from(self.source.den())
    }

    /// The time of the source from the start of `next`, the first step not begun, to the last
    /// beat: the lag a drop gives up, rounded up as `reached_now` rounds it, less what the drops
    /// before counted past theirs (`drop_over`). The sum of the drops is the time of the source
    /// rounded up once, where a span rounded up at each drop would add a nanosecond a drop.
    fn take_lag(&mut self, next: SimInstant) -> u64 {
        let Some(origin) = self.origin else {
            return 0;
        };
        let num = u128::from(self.source.num());
        let (parts, over) = (self.parts_since(origin), u128::from(self.drop_over));
        let span = parts.saturating_sub(over).div_ceil(num);
        // Under `num`, which is 32 bits wide.
        self.drop_over = u32::try_from(span * num + over - parts).unwrap_or(0);
        let reached = u128::from(origin.sim.0) + span;
        u64::try_from(reached.saturating_sub(u128::from(next.0))).unwrap_or(u64::MAX)
    }

    /// Computes again the instant reached and the last step due at it, under `anchor`: after
    /// the last beat or the origin moved.
    fn refresh(&mut self, anchor: RateAnchor) {
        self.reached = self.reached_now();
        self.last_due = self.reached.map(|at| tick_at(anchor, at));
        self.unsettled = false;
    }

    /// The last step due at the last beat under `anchor`: kept, or computed while a burst of
    /// beats is not settled yet.
    #[inline]
    fn last_due_under(&self, anchor: RateAnchor) -> Option<TickIndex> {
        if self.unsettled {
            return self.reached_now().map(|at| tick_at(anchor, at));
        }
        self.last_due
    }

    /// No beat counted since a new anchor: nothing reached, without a computation.
    fn forget_origin(&mut self) {
        self.origin = None;
        self.reached = None;
        self.last_due = None;
        self.unsettled = false;
    }
}

/// The clock of one track: which step comes next, when it is due, and how many steps the
/// next lot plays. Everything here is integer arithmetic on a few words: no allocation, no
/// lock, no read of a clock (the conductor passes its one reading of the monotonic clock).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TrackClock {
    anchor: RateAnchor,
    real: RealAnchor,
    /// The real instant the next step is due at, kept: computed again only when the lot
    /// returns, when a variable step is planned (its real anchor moves to that instant), at a
    /// new anchor, and when the speed or the rate changes; never at a wake of the conductor.
    next_due_at: Nanos,
    step: SimStep,
    step_mode: StepMode,
    mode: ClockMode,
    next: TickIndex,
    limits: CatchupLimits,
    variable: VariableBounds,
    substeps: u32,
    external: Option<ExternalBeats>,
    dropped: DropTotals,
    /// The output held a step due since the last lot of steps left: the lag grew while no lot
    /// could start, whatever place the output has given back since.
    held_by_output: bool,
    /// The real instant the variable step planned and not yet played lasts from: where the real
    /// anchor goes back to when its lot plays no step, so that the time it covered is the next
    /// step's. None once the step is played, and after a new anchor.
    planned_from: Option<Nanos>,
}

impl TrackClock {
    /// The clock of a track born at real instant `now`: step 0 at instant 0, due at `now`.
    pub fn new(rate: Rate, step_mode: StepMode, settings: ClockSettings, now: Nanos) -> Self {
        // Step 0 starts at instant 0, at the real anchor: it is due at `now`.
        Self {
            anchor: RateAnchor::at_birth(rate),
            real: RealAnchor {
                tick: TickIndex(0),
                sim: SimInstant(0),
                real: now,
                speed: settings.speed,
            },
            next_due_at: now,
            step: SimStep::of_rate(rate),
            step_mode,
            mode: settings.mode,
            next: TickIndex(0),
            limits: settings.limits,
            variable: settings.variable,
            substeps: settings.lockstep_substeps,
            external: None,
            dropped: DropTotals::default(),
            held_by_output: false,
            planned_from: None,
        }
    }

    /// The first step not begun.
    #[inline]
    pub fn next_tick(&self) -> TickIndex {
        self.next
    }

    /// The anchor of the rate.
    #[inline]
    pub fn anchor(&self) -> RateAnchor {
        self.anchor
    }

    /// The rate of the steps.
    #[inline]
    pub fn rate(&self) -> Rate {
        self.anchor.rate
    }

    /// The nominal step.
    #[inline]
    pub fn step(&self) -> SimStep {
        self.step
    }

    /// The real anchor.
    #[inline]
    pub fn real_anchor(&self) -> RealAnchor {
        self.real
    }

    /// The real anchor its steps are due under, none in the modes whose steps do not follow the
    /// real time (`as_fast_as_possible`, `lockstep`, `external`): the instant a step is due at says
    /// nothing there, and an image placed by it would drift from the steps.
    #[inline]
    pub(crate) fn real_pace(&self) -> Option<RealAnchor> {
        (self.mode == ClockMode::Realtime).then_some(self.real)
    }

    /// The clock mode.
    #[inline]
    pub fn mode(&self) -> ClockMode {
        self.mode
    }

    /// The step mode in effect: the one `frame.sim.step_mode` asks, but a fixed step in
    /// `lockstep`, which refuses a variable step (spec 343, precision 21). The step mode
    /// asked comes back when the track leaves `lockstep`.
    #[inline]
    pub fn step_mode(&self) -> StepMode {
        if self.mode == ClockMode::Lockstep {
            StepMode::Fixed
        } else {
            self.step_mode
        }
    }

    /// The step mode `frame.sim.step_mode` asks, whatever the clock mode refuses.
    #[inline]
    pub fn step_mode_asked(&self) -> StepMode {
        self.step_mode
    }

    /// Whether the step mode asked is refused by the clock mode: a variable step in `lockstep`.
    #[inline]
    pub fn step_mode_refused(&self) -> bool {
        self.mode == ClockMode::Lockstep && self.step_mode == StepMode::Variable
    }

    /// The bounds of catching up, as they run.
    #[inline]
    pub fn limits(&self) -> CatchupLimits {
        self.limits
    }

    /// The steps per image in lockstep.
    #[inline]
    pub fn lockstep_substeps(&self) -> u32 {
        self.substeps
    }

    /// What the track has dropped since it was born.
    #[inline]
    pub fn dropped(&self) -> DropTotals {
        self.dropped
    }

    /// Computes again the instant the next step is due at: after the next step, the real
    /// anchor or the instants of the steps changed.
    #[inline]
    fn refresh_next_due(&mut self) {
        self.next_due_at = self.due_at(self.next);
    }

    /// The real instant step `tick` is due at, under the real anchor: the anchor's instant
    /// plus the fewest real nanoseconds in which the simulated time from the anchor's step
    /// to `tick` passes at the track's speed.
    #[inline]
    pub fn due_at(&self, tick: TickIndex) -> Nanos {
        self.real.real_at(tick_start(self.anchor, tick))
    }

    /// The last step due at real instant `now` under the real anchor, if any: the step that
    /// contains the simulated instant reached at `now`, by the exact inverse (`tick_at`).
    #[inline]
    pub(crate) fn last_due_real(&self, now: Nanos) -> Option<TickIndex> {
        // Before the anchor, no step is due: the conversion would give the anchor's own.
        if now < self.real.real {
            return None;
        }
        Some(tick_at(self.anchor, self.real.sim_at(now)))
    }

    /// The last step due at the last beat of the external source, if a beat came since the
    /// clock was anchored: the last that starts at or before the instant it has reached, kept
    /// once the last burst of beats is settled. Read by the wake of an asleep track, which
    /// follows the beats as it sleeps.
    #[inline]
    pub(crate) fn last_due_external(&self) -> Option<TickIndex> {
        self.external.as_ref()?.last_due_under(self.anchor)
    }

    /// When the next step is due.
    pub fn next_due(&self) -> Due {
        match (self.mode, self.step_mode()) {
            (ClockMode::AsFastAsPossible, _) => Due::Now,
            (ClockMode::Lockstep, _) | (_, StepMode::Variable) => Due::NextImage,
            (ClockMode::Realtime, StepMode::Fixed) => Due::At(self.next_due_at),
            (ClockMode::External, StepMode::Fixed) => match self.last_due_external() {
                Some(last) if last >= self.next => Due::Now,
                _ => Due::NextBeat,
            },
        }
    }

    /// The next step is due at once: a new real anchor at `now`, and, under an external
    /// source, at its next beat. After a start, a resume after a pause, or a change of speed,
    /// rate or mode; a wake keeps the anchor where a track sleeps; no burst follows (CL-7).
    pub fn re_anchor(&mut self, now: Nanos) {
        self.real = RealAnchor {
            tick: self.next,
            sim: tick_start(self.anchor, self.next),
            real: now,
            speed: self.real.speed,
        };
        // The next step is the anchor's: due at `now`, without a division.
        self.next_due_at = now;
        self.held_by_output = false;
        self.planned_from = None;
        if let Some(beats) = &mut self.external {
            beats.forget_origin();
        }
    }

    /// The track goes back: its next step is `next` again, due at `now`, as after a resume. It
    /// begins at `start`, the instant it began at when it was first played, if it is known. The
    /// anchor of the rate stays while it gives that instant, so that the steps played again begin
    /// where they did.
    #[cfg(feature = "rollback")]
    pub(crate) fn go_back(&mut self, next: TickIndex, start: Option<SimInstant>, now: Nanos) {
        let under_anchor = tick_start(self.anchor, next);
        let start = start.unwrap_or(under_anchor);
        if next < self.anchor.tick || start != under_anchor {
            self.anchor = RateAnchor {
                tick: next,
                instant: start,
                rate: self.anchor.rate,
            };
        }
        self.next = next;
        self.re_anchor(now);
    }

    /// Computes once what the beats recorded since the last call reached, at a fixed step:
    /// called after a burst of beats, before the clock is read again; nothing when no beat
    /// came. A read before it computes the value itself, and keeps nothing.
    #[inline]
    pub fn settle_beats(&mut self) {
        if self.step_mode() == StepMode::Fixed
            && let Some(beats) = &mut self.external
            && beats.unsettled
        {
            beats.refresh(self.anchor);
        }
    }

    /// The output holds a step due: no place for it, so no lot leaves. Were the lag to pass
    /// `max_backlog_ticks` before a lot of steps leaves, the output is its cause, even when it gave
    /// a place back just before.
    #[inline]
    pub(crate) fn hold_by_output(&mut self) {
        self.held_by_output = true;
    }

    /// Plans the next lot at real instant `now`, with `pending` steps published and not yet
    /// taken by the output: as many steps as are due, at most `max_ticks_per_job` and as
    /// many as the segment index of a slot still holds (`max_pending_ticks − pending`). More
    /// than `max_backlog_ticks` steps due drops the lag: the steps due but one are never
    /// played, the drop is counted and given back, and the track restarts on time from the
    /// same step. The lot's steps are begun by `complete_lot`; no allocation.
    ///
    /// `lockstep` is at a fixed step: a variable step is refused there (`step_mode`).
    pub fn plan_lot(&mut self, now: Nanos, pending: u32) -> LotPlan {
        let room = self.limits.max_pending_ticks.saturating_sub(pending);
        let mut plan = LotPlan::none(self.next, self.anchor, self.step);
        if self.step_mode() == StepMode::Variable {
            if room > 0 {
                let duration = self.variable_duration(now);
                plan.ticks = 1;
                plan.variable_ns = Some(duration);
                plan.step = SimStep::of_duration(duration);
                self.planned_from = Some(self.real.real);
                self.real.real = now;
                self.refresh_next_due();
            }
            return plan;
        }
        let most = self.limits.max_ticks_per_job.min(room);
        // Under an external source, the instant its last beat reached, kept: the steps due
        // follow from it, and so does the time dropped.
        let (last, reached) = match self.mode {
            ClockMode::Lockstep => {
                plan.ticks = self.substeps.min(room);
                return plan;
            }
            ClockMode::AsFastAsPossible => {
                plan.ticks = most;
                return plan;
            }
            ClockMode::Realtime => (self.last_due_real(now), None),
            ClockMode::External => {
                self.settle_beats();
                self.external
                    .as_ref()
                    .map_or((None, None), |beats| (beats.last_due, beats.reached))
            }
        };
        let Some(last) = last.filter(|last| *last >= self.next) else {
            return plan;
        };
        let mut backlog = (last.0 - self.next.0).saturating_add(1);
        self.held_by_output |= room == 0;
        if backlog > u64::from(self.limits.max_backlog_ticks) {
            plan.dropped = Some(self.drop_lag(backlog, now, reached));
            backlog = 1;
        }
        plan.ticks = t3dd_base::saturated_u32_of(backlog).min(most);
        // A lot leaves: the lag after it starts again; none, the output still holds the step.
        self.held_by_output = room == 0;
        plan
    }

    /// Drops the lag of `backlog` steps due: counted, then a new anchor so that
    /// the next step is due now (at the current beat, under an external source).
    /// `reached` is the instant the last beat of the source reached, in the external mode.
    fn drop_lag(&mut self, backlog: u64, now: Nanos, reached: Option<SimInstant>) -> TimeDropped {
        // The lag of the first step not begun, taken before the new anchor: driven by a source, in
        // the source's time, whatever real time passed or the track's speed; otherwise in real
        // time.
        let next = tick_start(self.anchor, self.next);
        let lag = match (reached, &mut self.external) {
            (Some(_), Some(beats)) => beats.take_lag(next),
            _ => now.0.saturating_sub(self.next_due_at.0),
        };
        let dropped = TimeDropped {
            ticks: backlog - 1,
            real_ns: lag,
            cause: if self.held_by_output {
                DropCause::OutputLate
            } else {
                DropCause::SimulationLate
            },
        };
        self.dropped.add(dropped);
        self.re_anchor(now);
        // Only the external mode reads what the beats reached; the way back to it is a new
        // anchor, which empties them.
        if self.mode == ClockMode::External
            && let Some(beats) = &mut self.external
        {
            beats.origin = Some(BeatOrigin {
                sim: self.real.sim,
                beat: beats.last,
            });
            beats.refresh(self.anchor);
        }
        dropped
    }

    /// The shortest and the longest durations of a variable step, in simulated nanoseconds:
    /// the nominal step divided by `frame.sim.variable.min_step_fraction`, at least a
    /// nanosecond (a step of no duration is not a step), and times
    /// `frame.sim.variable.max_step_ticks`.
    #[inline]
    fn variable_span(&self) -> (u64, u64) {
        let nominal = self.step.duration_ns;
        let shortest = (nominal / u64::from(self.variable.min_step_fraction.get())).max(1);
        let longest = nominal
            .saturating_mul(u64::from(self.variable.max_step_ticks))
            .max(shortest);
        (shortest, longest)
    }

    /// At a variable step in real time, the real instant the next step is to start at to reach
    /// the simulated instant `sim`: the instant the time reaches it, or sooner, when one step
    /// cannot cover it (`frame.sim.variable.max_step_ticks`), the instant the next step covers
    /// its longest, so that the steps before it lose no time. What a deadline in simulated time
    /// asks of the master's images; a few integer operations.
    #[inline]
    pub(crate) fn variable_reach(&self, sim: SimInstant) -> Nanos {
        let (_, longest) = self.variable_span();
        let furthest = self
            .real
            .real
            .saturating_add(NanoDuration(self.real.speed.real_span(longest)));
        self.real.real_at(sim).min(furthest)
    }

    /// The duration of a variable step planned at `now`: the real time since the last one
    /// at the track's speed in real time, the nominal step otherwise; within the bounds.
    fn variable_duration(&self, now: Nanos) -> u64 {
        let (shortest, longest) = self.variable_span();
        let wanted = match self.mode {
            ClockMode::Realtime => self
                .real
                .speed
                .sim_span(now.0.saturating_sub(self.real.real.0)),
            ClockMode::AsFastAsPossible | ClockMode::External | ClockMode::Lockstep => {
                self.step.duration_ns
            }
        };
        wanted.clamp(shortest, longest)
    }

    /// Takes back a lot of `plan` that played `completed` of its steps (fewer when a pause
    /// ended it at a boundary): the step after the last played is the next one. After a
    /// variable step, the anchor moves to the end of that step; a variable step not played gives
    /// back the real time it was to cover, unless a new anchor was set meanwhile.
    pub fn complete_lot(&mut self, plan: &LotPlan, completed: u32) {
        let done = completed.min(plan.ticks);
        let planned_from = self.planned_from.take();
        if done == 0 {
            // A variable step planned and not played: the real time it covered is not lost, the
            // next one lasts it too.
            if plan.variable_ns.is_some()
                && let Some(from) = planned_from
            {
                self.real.real = from;
                self.refresh_next_due();
            }
            return;
        }
        self.next = TickIndex(plan.first.0.saturating_add(u64::from(done)));
        self.held_by_output = false;
        if plan.variable_ns.is_some() {
            let end = plan.clock(done - 1).end;
            self.anchor = RateAnchor {
                tick: self.next,
                instant: end,
                rate: self.anchor.rate,
            };
            self.real.tick = self.next;
            self.real.sim = end;
            // Nothing of the beats to follow: at a variable step what the beats reached is not
            // kept (the origin, the last beat and the count of beats are), and the step mode
            // changes only once this step is played, by a new anchor that empties the origin
            // and what the beats reached.
        }
        self.refresh_next_due();
    }

    /// The speed changes: `frame.time_scale`, applied at the boundary; the next step is due
    /// at once.
    pub fn set_speed(&mut self, speed: SimSpeed, now: Nanos) {
        self.real.speed = speed;
        self.re_anchor(now);
    }

    /// The clock mode changes: `frame.clock_mode`, applied at the boundary; the next step is
    /// due at once (under an external source, at its next beat).
    pub fn set_mode(&mut self, mode: ClockMode, now: Nanos) {
        let step_mode = self.step_mode();
        self.mode = mode;
        if self.step_mode() == step_mode {
            self.re_anchor(now);
        } else {
            // In or out of lockstep, a variable step asked: the steps go on at the rate.
            self.reload_rate(self.anchor.rate, now);
        }
    }

    /// The step mode changes: `frame.sim.step_mode`, applied at step 1c of step k and
    /// valid from step k + 1, the anchor set by the end of step k (§3.3): called once step
    /// k is played. The instants go on from the next step's start.
    pub fn set_step_mode(&mut self, step_mode: StepMode, now: Nanos) {
        self.step_mode = step_mode;
        self.reload_rate(self.anchor.rate, now);
    }

    /// The rate changes: `frame.sim.rate_hz`, at the reload of the track's clock, at its
    /// service point (`reload(resource("track_clock"))`). The first step not played is the
    /// first at the new rate: it keeps its start instant, and the steps after it follow the
    /// new rate. Gives back that step, which the record of the session writes ("rate r from
    /// step k") and a replay forces.
    pub fn reload_rate(&mut self, rate: Rate, now: Nanos) -> TickIndex {
        self.anchor = self.anchor.moved_to(self.next, rate);
        self.step = SimStep::of_rate(rate);
        self.re_anchor(now);
        self.next
    }

    /// The bounds of catching up change: at the reload of the ring of frame slots, when the
    /// segment index of each slot is reserved for the new `max_pending_ticks`.
    pub fn reload_limits(&mut self, limits: CatchupLimits) {
        self.limits = limits;
    }

    /// The bounds of a variable step change: at the boundary.
    pub fn set_variable_bounds(&mut self, bounds: VariableBounds) {
        self.variable = bounds;
    }

    /// The steps per image in lockstep change: with the track's clock, since the rate the
    /// track is imposed in lockstep follows them (`lockstep_rate`).
    pub fn set_lockstep_substeps(&mut self, substeps: u32) {
        self.substeps = substeps;
    }

    /// The source that drives the clock in the external mode, and its rate: its beats are
    /// counted from the next one.
    pub fn set_external_source(&mut self, source: Rate) {
        self.external = Some(ExternalBeats::new(source));
    }

    /// A beat of the external source: the images its number says passed since the beat before when
    /// the source gives numbers, the beat after that one otherwise; a source may number some of
    /// its beats only, a beat without a number standing at the number after the last. The first
    /// beat after an anchor is the one the next step is due at; the steps due at a later beat
    /// follow from its distance to that one and the source's rate, exactly. A source whose image
    /// number goes back (a source restarted, a number that wrapped) starts again from that beat:
    /// the next step is due at it, and the steps due before it and not begun yet stay due.
    ///
    /// Recorded only: a caller settles the burst by `settle_beats` after its last beat, which
    /// computes once what it reached. A read made before computes the value itself and keeps
    /// nothing: right, but computed again at each read.
    pub fn external_beat(&mut self, image: Option<u64>) {
        let (anchor, next) = (self.anchor, self.next);
        let Some(beats) = &mut self.external else {
            return;
        };
        let expected = beats.number.map(|number| number.saturating_add(1));
        let (passed, went_back) = match (image, beats.number) {
            (Some(image), Some(number)) if image >= number => (image - number, false),
            (Some(_), Some(_)) => (1, true),
            // No number to compare: the beat after the last.
            _ => (1, false),
        };
        // The start of the next step, computed only where the origin may move. Steps due before a
        // source went back stay due: its origin moves only when none waits.
        let start = (beats.origin.is_none() || went_back).then(|| tick_start(anchor, next));
        let moved = start.filter(|&start| !beats.reach(start));
        beats.last = beats.last.saturating_add(passed);
        beats.number = image.or(expected);
        if let Some(sim) = moved {
            beats.origin = Some(BeatOrigin {
                sim,
                beat: beats.last,
            });
        }
        beats.unsettled = true;
    }
}

/// The `auto` rule of `frame.lockstep.substeps`: the whole number nearest to the ratio of
/// the project's rate to the output's (a half rounded up), within the bounds the setting
/// declares (`FrameLockstepSettings::SUBSTEPS_RANGE`). 120 per second over an output at
/// 24000/1001 gives 5.
pub fn lockstep_substeps(project: Rate, output: Rate) -> u32 {
    let bounds = FrameLockstepSettings::SUBSTEPS_RANGE;
    let above = u128::from(project.num()) * u128::from(output.den());
    let below = u128::from(project.den()) * u128::from(output.num());
    t3dd_base::saturated_u32_of_u128(nearest_quotient(above, below))
        .clamp(*bounds.start(), *bounds.end())
}

/// The rate a track runs at in lockstep: `substeps` times the output's rate, so that a
/// whole number of steps covers each image (120000/1001 for 5 steps per image at
/// 24000/1001). `None` when it does not fit a rate (32-bit terms, a period of at least one
/// nanosecond).
pub fn lockstep_rate(output: Rate, substeps: NonZeroU32) -> Option<Rate> {
    let mut factor = substeps.get();
    let mut den = output.den();
    // Reduced first, so that a fraction whose product passes 32 bits but whose result
    // does not is kept.
    let divisor = t3dd_base::greatest_common_divisor_u32(factor, den);
    factor /= divisor;
    den /= divisor;
    let num = u32::try_from(u64::from(output.num()) * u64::from(factor)).ok()?;
    Rate::new(num, den).ok()
}

#[cfg(test)]
mod tests {
    use super::super::anchor::SimClock;
    use super::*;
    use crate::conductor::FrameSettings;

    /// The steps of an image in lockstep: five, the count of 120 per second over a film at
    /// 24000/1001, which the tests of lockstep play.
    const LOCKSTEP_SUBSTEPS: u32 = 5;

    /// The settings of a clock in `mode` at `rate`, at the declared defaults but for the steps
    /// of an image.
    fn settings(mode: ClockMode, rate: Rate) -> ClockSettings {
        ClockSettings {
            mode,
            lockstep_substeps: LOCKSTEP_SUBSTEPS,
            ..FrameSettings::default()
                .track_clock
                .clock_settings(mode, rate, None)
        }
    }

    /// A clock at a fixed step of `rate`, born at 0, following an external source.
    fn external_clock(rate: Rate) -> TrackClock {
        TrackClock::new(
            rate,
            StepMode::Fixed,
            settings(ClockMode::External, rate),
            Nanos(0),
        )
    }

    #[test]
    fn lockstep_imposes_a_whole_count_of_steps_per_image() {
        let film = Rate::new_const(24_000, 1_001);
        assert_eq!(lockstep_substeps(Rate::whole(120), film), 5);
        assert_eq!(lockstep_substeps(Rate::whole(120), Rate::whole(60)), 2);
        assert_eq!(lockstep_substeps(Rate::whole(30), Rate::whole(60)), 1);
        // The rule keeps within the bounds of `frame.lockstep.substeps`: 1 000 steps per
        // second over an image every two seconds would be 2 000.
        assert_eq!(
            lockstep_substeps(Rate::whole(1_000), Rate::new_const(1, 2)),
            *FrameLockstepSettings::SUBSTEPS_RANGE.end()
        );
        let Some(five) = NonZeroU32::new(5) else {
            panic!("five is not zero");
        };
        assert_eq!(
            lockstep_rate(film, five),
            Some(Rate::new_const(120_000, 1_001))
        );
        assert_eq!(lockstep_rate(Rate::whole(2), five), Some(Rate::whole(10)));
        assert_eq!(lockstep_rate(Rate::new_const(4_000_000_000, 7), five), None);
    }

    #[test]
    fn lockstep_plays_its_substeps() {
        let rate = Rate::whole(120);
        let mut clock = TrackClock::new(
            rate,
            StepMode::Fixed,
            settings(ClockMode::Lockstep, rate),
            Nanos(0),
        );
        assert_eq!(clock.next_due(), Due::NextImage);
        let plan = clock.plan_lot(Nanos(0), 0);
        assert_eq!(plan.ticks, 5);
        clock.complete_lot(&plan, plan.ticks);
        assert_eq!(clock.next_tick(), TickIndex(5));
    }

    #[test]
    fn external_beats_drive_the_steps_without_drift() {
        let rate = Rate::new_const(24_000, 1_001);
        let mut clock = external_clock(rate);
        clock.set_external_source(rate);
        assert_eq!(clock.next_due(), Due::NextBeat);
        for beat in 0..10_000_u64 {
            clock.external_beat(None);
            assert_eq!(clock.next_due(), Due::Now);
            // Real time plays no part: the beat alone says what is due.
            let plan = clock.plan_lot(Nanos(u64::MAX), 0);
            assert_eq!(plan.ticks, 1, "beat {beat}");
            assert_eq!(plan.first, TickIndex(beat));
            clock.complete_lot(&plan, 1);
            assert_eq!(clock.next_due(), Due::NextBeat);
        }
    }

    #[test]
    fn variable_step_follows_real_time_within_bounds() {
        let rate = Rate::whole(120);
        let mut clock = TrackClock::new(
            rate,
            StepMode::Variable,
            settings(ClockMode::Realtime, rate),
            Nanos(0),
        );
        let plan = clock.plan_lot(Nanos(5_000_000), 0);
        assert_eq!(plan.variable_ns, Some(5_000_000));
        assert_eq!(plan.clock(0).end, SimInstant(5_000_000));
        clock.complete_lot(&plan, 1);
        // Far later: at most eight nominal steps.
        let plan = clock.plan_lot(Nanos(10_000_000_000), 0);
        assert_eq!(plan.variable_ns, Some(8 * 8_333_333));
        assert_eq!(plan.clock(0).start, SimInstant(5_000_000));
        clock.complete_lot(&plan, 1);
        // At once: at least a sixty-fourth of a step.
        let plan = clock.plan_lot(Nanos(10_000_000_000), 0);
        assert_eq!(plan.variable_ns, Some(8_333_333 / 64));
        // Back to a fixed step: the instants go on from the end of the last one.
        clock.complete_lot(&plan, 1);
        clock.set_step_mode(StepMode::Fixed, Nanos(10_000_000_000));
        let start = 5_000_000 + 8 * 8_333_333 + 8_333_333 / 64;
        assert_eq!(clock.anchor().instant, SimInstant(start));
        assert_eq!(
            SimClock::of_tick(clock.anchor(), TickIndex(4)).start,
            SimInstant(start + 8_333_333)
        );
    }

    /// A variable step planned whose lot plays no step, outside a pause: the real time it was to
    /// cover is the next step's, never lost; a new anchor set meanwhile is kept.
    #[test]
    fn a_variable_step_not_played_keeps_its_time() {
        let rate = Rate::whole(120);
        let mut clock = TrackClock::new(
            rate,
            StepMode::Variable,
            settings(ClockMode::Realtime, rate),
            Nanos(0),
        );
        let given_up = clock.plan_lot(Nanos(5_000_000), 0);
        clock.complete_lot(&given_up, 0);
        let plan = clock.plan_lot(Nanos(9_000_000), 0);
        assert_eq!(plan.variable_ns, Some(9_000_000));
        // Anchored again while the lot is out, as at a resume: what it covered is not given back.
        clock.re_anchor(Nanos(20_000_000));
        clock.complete_lot(&plan, 0);
        let plan = clock.plan_lot(Nanos(23_000_000), 0);
        assert_eq!(plan.variable_ns, Some(3_000_000));
    }

    /// The output held the steps due until the lag passed the limit, and gave a place back just
    /// before the lot is planned: the output is the cause all the same. Held then let go in time,
    /// a later lag is the simulation's.
    #[test]
    fn a_place_given_back_late_leaves_the_cause_to_the_output() {
        let rate = Rate::whole(120);
        let clock = TrackClock::new(
            rate,
            StepMode::Fixed,
            settings(ClockMode::Realtime, rate),
            Nanos(0),
        );
        let full = clock.limits().max_pending_ticks;
        let cause = |clock: &mut TrackClock, now: u64| {
            let dropped = clock.plan_lot(Nanos(now), 0).dropped;
            dropped.map(|dropped| dropped.cause)
        };
        let mut pending = clock;
        assert_eq!(pending.plan_lot(Nanos(0), full).ticks, 0);
        assert_eq!(
            cause(&mut pending, NS_PER_SECOND),
            Some(DropCause::OutputLate)
        );
        let mut without_slot = clock;
        without_slot.hold_by_output();
        assert_eq!(
            cause(&mut without_slot, NS_PER_SECOND),
            Some(DropCause::OutputLate)
        );
        let mut let_go = clock;
        assert_eq!(let_go.plan_lot(Nanos(0), full).ticks, 0);
        let plan = let_go.plan_lot(Nanos(0), 0);
        let_go.complete_lot(&plan, plan.ticks);
        assert_eq!(
            cause(&mut let_go, NS_PER_SECOND),
            Some(DropCause::SimulationLate)
        );
    }

    /// A source that numbers some of its beats only: each beat counts once, and the images its
    /// numbers say passed are counted, whichever beats carry them.
    #[test]
    fn beats_numbered_now_and_then_count_once() {
        let rate = Rate::whole(120);
        let mut clock = external_clock(rate);
        clock.set_external_source(rate);
        let images = [
            (None, 1),
            (None, 1),
            (Some(1_001), 1),
            (None, 1),
            (None, 1),
            (Some(1_004), 1),
            // Two images missed, said by the number.
            (Some(1_007), 3),
            (None, 1),
            (Some(1_008), 0),
        ];
        for (at, (image, due)) in images.into_iter().enumerate() {
            clock.external_beat(image);
            let plan = clock.plan_lot(Nanos(0), 0);
            assert_eq!(plan.ticks, due, "beat {at}, {image:?}");
            assert_eq!(plan.dropped, None, "beat {at}, {image:?}");
            clock.complete_lot(&plan, plan.ticks);
        }
    }

    /// A source whose number goes back while steps wait: the steps due stay due, and the beat
    /// that went back makes one more.
    #[test]
    fn a_source_that_goes_back_loses_no_step_due() {
        let rate = Rate::whole(120);
        let mut clock = external_clock(rate);
        clock.set_external_source(rate);
        for image in [1_000, 1_001, 1_002, 5] {
            clock.external_beat(Some(image));
        }
        let plan = clock.plan_lot(Nanos(0), 0);
        assert_eq!((plan.ticks, plan.dropped), (4, None));
    }

    /// The time dropped under a source whose beats are no whole count of nanoseconds apart: the
    /// sum of the drops is the time of the source, without a nanosecond more at each.
    #[test]
    fn the_time_dropped_under_a_source_never_drifts() {
        const DROPS: u64 = 1_000;
        let rate = Rate::whole(120);
        // A third of a nanosecond over at each beat.
        let source = Rate::whole(60);
        let mut clock = external_clock(rate);
        clock.set_external_source(source);
        let past = u64::from(clock.limits().max_backlog_ticks);
        clock.external_beat(None);
        for _ in 0..DROPS {
            for _ in 0..past {
                clock.external_beat(None);
            }
            let plan = clock.plan_lot(Nanos(0), 0);
            // The lot refused: the next step stays the first, and each drop starts at its start.
            assert!(plan.dropped.is_some());
        }
        // The time of the source, rounded up once.
        let parts = u128::from(DROPS * past) * u128::from(NS_PER_SECOND);
        let exact = parts.div_ceil(u128::from(source.num()));
        assert_eq!(u128::from(clock.dropped().real_ns), exact);
    }

    #[test]
    fn external_source_that_goes_back_starts_again() {
        let rate = Rate::whole(120);
        let mut clock = external_clock(rate);
        clock.set_external_source(rate);
        let beat = |clock: &mut TrackClock, image: u64| {
            clock.external_beat(Some(image));
            let plan = clock.plan_lot(Nanos(0), 0);
            clock.complete_lot(&plan, plan.ticks);
            plan.ticks
        };
        for image in 1_000..1_010 {
            assert_eq!(beat(&mut clock, image), 1, "image {image}");
        }
        // The source restarts: its numbers go back, and the steps go on at once, one per
        // beat, instead of waiting for the numbers to pass 1 009 again.
        for image in 5..10 {
            assert_eq!(beat(&mut clock, image), 1, "image {image}");
        }
        assert_eq!(clock.next_tick(), TickIndex(15));
    }

    /// The instant the last beat reached and the step due at it, as kept at a fixed step once
    /// the beats are settled, against the same computed afresh.
    fn kept_external_is_fresh(clock: &TrackClock, after: &str) {
        assert_eq!(
            clock.step_mode,
            StepMode::Fixed,
            "{after}: kept at a fixed step"
        );
        let Some(beats) = clock.external else {
            panic!("{after}: no source");
        };
        assert!(!beats.unsettled, "{after}: settled");
        let reached = beats.reached_now();
        assert_eq!(beats.reached, reached, "{after}");
        assert_eq!(
            beats.last_due,
            reached.map(|at| tick_at(clock.anchor, at)),
            "{after}"
        );
    }

    /// The times this thread computed what the last beat of a source reached, whoever asked.
    fn reached_computed() -> u64 {
        REACHED_COMPUTED.with(core::cell::Cell::get)
    }

    #[test]
    fn kept_external_follows_every_change() {
        let rate = Rate::new_const(24_000, 1_001);
        let mut clock = external_clock(rate);
        // A source at another rate than the track's: the instant reached is not a step's.
        clock.set_external_source(Rate::whole(30));
        kept_external_is_fresh(&clock, "a source");
        let mut image = 1_000;
        // A burst of beats, settled as the conductor does after the beats of a cycle.
        let mut burst = |clock: &mut TrackClock, count: u32| {
            for _ in 0..count {
                image += 1;
                clock.external_beat(Some(image));
            }
            clock.settle_beats();
        };
        for _ in 0..3 {
            burst(&mut clock, 1);
            kept_external_is_fresh(&clock, "a beat");
        }
        // Between two beats, nothing is computed again: neither by the conductor's wakes nor
        // by the lot they launch, whatever path would compute it.
        let computed = reached_computed();
        for _ in 0..100 {
            assert_eq!(clock.next_due(), Due::Now);
        }
        let mut played = 0;
        while clock.next_due() == Due::Now {
            let plan = clock.plan_lot(Nanos(1), 0);
            clock.complete_lot(&plan, plan.ticks);
            played += plan.ticks;
        }
        // Two beats past the first at 30 per second reach 66.7 ms: steps 0 and 1 were due.
        assert_eq!(played, 2);
        assert_eq!(reached_computed(), computed);
        kept_external_is_fresh(&clock, "a lot");
        // A source whose numbers go back.
        clock.external_beat(Some(3));
        clock.settle_beats();
        kept_external_is_fresh(&clock, "a source that goes back");
        // A new anchor, then a beat after it.
        clock.re_anchor(Nanos(2));
        kept_external_is_fresh(&clock, "a new anchor");
        burst(&mut clock, 1);
        kept_external_is_fresh(&clock, "a beat after a new anchor");
        // Far more beats in a burst than the lag allows: dropped.
        burst(&mut clock, 1_000);
        let plan = clock.plan_lot(Nanos(3), 0);
        assert!(plan.dropped.is_some());
        kept_external_is_fresh(&clock, "time dropped");
        clock.complete_lot(&plan, plan.ticks);
        kept_external_is_fresh(&clock, "the lot after");
        // A change of rate, then a beat at the new rate.
        let _ = clock.reload_rate(Rate::whole(60), Nanos(4));
        kept_external_is_fresh(&clock, "a rate");
        burst(&mut clock, 1);
        kept_external_is_fresh(&clock, "a beat at the new rate");
        // A change of speed.
        let Some(quarter) = SimSpeed::new(0.25) else {
            panic!("0.25 is a speed");
        };
        clock.set_speed(quarter, Nanos(5));
        kept_external_is_fresh(&clock, "a speed");
        burst(&mut clock, 1);
        // Variable steps, their rate anchor moved at each, then a fixed step again.
        clock.set_step_mode(StepMode::Variable, Nanos(6));
        burst(&mut clock, 2);
        let plan = clock.plan_lot(Nanos(7), 0);
        assert!(plan.variable_ns.is_some());
        clock.complete_lot(&plan, 1);
        clock.set_step_mode(StepMode::Fixed, Nanos(8));
        kept_external_is_fresh(&clock, "a fixed step again");
        burst(&mut clock, 1);
        kept_external_is_fresh(&clock, "a beat at a fixed step again");
        // A change of mode.
        clock.set_mode(ClockMode::Realtime, Nanos(9));
        kept_external_is_fresh(&clock, "a mode");
    }

    #[test]
    fn kept_external_is_computed_at_a_fixed_step_only() {
        let rate = Rate::whole(3);
        let mut clock = external_clock(rate);
        // A beat 999 999 999 ns after the first: within step 2, a nanosecond before step 3.
        clock.set_external_source(Rate::new_const(1_000_000_000, 999_999_999));
        clock.external_beat(Some(0));
        clock.external_beat(Some(1));
        clock.settle_beats();
        kept_external_is_fresh(&clock, "a fixed step");
        assert_eq!(clock.last_due_external(), Some(TickIndex(2)));
        // At a variable step under the source, nobody reads what a beat reached: nothing
        // computes it, at a beat, at its settling nor at a step whose end moves the rate anchor.
        clock.set_step_mode(StepMode::Variable, Nanos(0));
        let computed = reached_computed();
        for image in 2..10 {
            clock.external_beat(Some(image));
            clock.settle_beats();
            assert_eq!(clock.next_due(), Due::NextImage);
            let plan = clock.plan_lot(Nanos(0), 0);
            assert!(plan.variable_ns.is_some());
            clock.complete_lot(&plan, plan.ticks);
        }
        assert_eq!(reached_computed(), computed);
        // Back to a fixed step: nothing left of before is kept, and the beats are followed
        // again from the next one.
        clock.set_step_mode(StepMode::Fixed, Nanos(0));
        kept_external_is_fresh(&clock, "back to a fixed step");
        assert_eq!(clock.next_due(), Due::NextBeat);
        clock.external_beat(Some(10));
        clock.settle_beats();
        kept_external_is_fresh(&clock, "a beat at a fixed step again");
        assert_eq!(clock.next_due(), Due::Now);
    }

    #[test]
    fn a_beat_reaches_its_step_from_an_origin_off_the_whole_periods() {
        // A period of 41 708 333⅓ ns, for the track and its source: one step per beat.
        let rate = Rate::new_const(24_000, 1_001);
        let mut clock = external_clock(rate);
        clock.set_external_source(rate);
        // The steps due, played in as many lots as it takes: the last one played.
        let play_due = |clock: &mut TrackClock| {
            while clock.next_due() == Due::Now {
                let plan = clock.plan_lot(Nanos(1), 0);
                assert!(plan.ticks > 0 && plan.dropped.is_none());
                clock.complete_lot(&plan, plan.ticks);
            }
            clock.next_tick()
        };
        // Two beats from step 0: steps 0 and 1 played.
        clock.external_beat(Some(0));
        clock.external_beat(Some(1));
        clock.settle_beats();
        assert_eq!(play_due(&mut clock), TickIndex(2));
        // A new real anchor keeps the rate anchor at step 0: the next beat is the origin, at
        // the start of step 2, 83 416 666⅔ ns rounded down to 83 416 666.
        clock.re_anchor(Nanos(1));
        clock.external_beat(Some(2));
        clock.external_beat(Some(3));
        clock.settle_beats();
        // One beat after the origin: 41 708 333⅓ ns, rounded up to 41 708 334, reach
        // 125 125 000 ns, the start of step 3 (exactly 3 × 41 708 333⅓): step 3 is due. A
        // span rounded down would stop a nanosecond short, at step 2.
        let Some(beats) = clock.external else {
            panic!("a source");
        };
        assert_eq!(beats.reached, Some(SimInstant(125_125_000)));
        assert_eq!(clock.last_due_external(), Some(TickIndex(3)));
        assert_eq!(play_due(&mut clock), TickIndex(4));
    }

    #[test]
    fn a_burst_of_beats_is_computed_once() {
        let rate = Rate::new_const(24_000, 1_001);
        let mut clock = external_clock(rate);
        // A source at another rate than the track's, and a burst whose numbers go back once.
        clock.set_external_source(Rate::whole(30));
        let burst = [1_000, 1_001, 1_002, 7, 8, 9, 10, 11];
        // The same beats, each settled as it comes: what the burst must keep at its end.
        let mut each = clock;
        for image in burst {
            each.external_beat(Some(image));
            each.settle_beats();
        }
        let computed = reached_computed();
        for image in burst {
            clock.external_beat(Some(image));
        }
        assert_eq!(reached_computed(), computed, "recorded, not computed");
        // A read before the burst is settled computes the value itself, right, and keeps
        // nothing; a lot planned then settles it first.
        assert_eq!(clock.last_due_external(), each.last_due_external());
        assert_eq!(clock.next_due(), each.next_due());
        let mut planned = clock;
        let mut planned_each = each;
        assert_eq!(
            planned.plan_lot(Nanos(1), 0),
            planned_each.plan_lot(Nanos(1), 0)
        );
        assert_eq!(planned.external, planned_each.external);
        // Settled once: one computation, and the values of a burst settled beat by beat.
        let computed = reached_computed();
        clock.settle_beats();
        assert_eq!(reached_computed(), computed + 1);
        assert_eq!(clock.external, each.external);
        kept_external_is_fresh(&clock, "a burst");
        // Settled again without a beat: nothing.
        let computed = reached_computed();
        clock.settle_beats();
        for _ in 0..100 {
            assert_eq!(clock.next_due(), Due::Now);
        }
        assert_eq!(reached_computed(), computed);
    }

    #[test]
    fn dropped_time_computes_the_beats_under_the_source_only() {
        let rate = Rate::whole(120);
        let mut clock = external_clock(rate);
        clock.set_external_source(Rate::whole(30));
        // Far more beats than the lag allows, under the source: time is dropped, and what the
        // last beat reached is computed once, from the new origin at the step that follows.
        let backlog = u64::from(clock.limits().max_backlog_ticks);
        for image in 0..=backlog * 2 {
            clock.external_beat(Some(image));
        }
        clock.settle_beats();
        let computed = reached_computed();
        let plan = clock.plan_lot(Nanos(1), 0);
        assert!(plan.dropped.is_some());
        assert_eq!(reached_computed(), computed + 1);
        kept_external_is_fresh(&clock, "time dropped under the source");
        let Some(beats) = clock.external else {
            panic!("a source");
        };
        assert_eq!(beats.reached, Some(tick_start(clock.anchor, clock.next)));
        assert_eq!(beats.last_due, Some(clock.next));
        clock.complete_lot(&plan, plan.ticks);
        // In real time, the source still set and its beats past: nobody reads what a beat
        // reached, so time dropped computes nothing and keeps nothing.
        clock.set_mode(ClockMode::Realtime, Nanos(2));
        let later = Nanos(2 + rate.instant_ns(backlog * 2).try_into().unwrap_or(u64::MAX));
        let computed = reached_computed();
        let plan = clock.plan_lot(later, 0);
        assert!(plan.dropped.is_some());
        assert_eq!(reached_computed(), computed);
        let Some(beats) = clock.external else {
            panic!("a source");
        };
        assert_eq!(beats.origin, None);
        assert_eq!(beats.reached, None);
        assert_eq!(beats.last_due, None);
    }

    #[test]
    fn variable_step_in_lockstep_plays_fixed_steps() {
        let rate = Rate::whole(120);
        let mut clock = TrackClock::new(
            rate,
            StepMode::Variable,
            settings(ClockMode::Realtime, rate),
            Nanos(0),
        );
        // A variable step of the real time gone by, before the track enters lockstep.
        let plan = clock.plan_lot(Nanos(3_000_000), 0);
        assert_eq!(plan.variable_ns, Some(3_000_000));
        clock.complete_lot(&plan, plan.ticks);
        clock.set_mode(ClockMode::Lockstep, Nanos(4_000_000));
        // In lockstep the variable step is refused: fixed steps of the rate, one turn of them.
        assert_eq!(clock.step_mode(), StepMode::Fixed);
        let plan = clock.plan_lot(Nanos(5_000_000), 0);
        assert_eq!(plan.variable_ns, None);
        assert_eq!(plan.step, SimStep::of_rate(rate));
        // Out of lockstep, the step mode asked comes back.
        clock.set_mode(ClockMode::Realtime, Nanos(6_000_000));
        assert_eq!(clock.step_mode(), StepMode::Variable);
    }

    #[test]
    fn kept_due_instant_follows_every_change() {
        let rate = Rate::whole(120);
        let mut clock = TrackClock::new(
            rate,
            StepMode::Fixed,
            settings(ClockMode::Realtime, rate),
            Nanos(5),
        );
        let kept = |clock: &TrackClock, after: &str| {
            assert_eq!(
                clock.next_due_at,
                clock.due_at(clock.next_tick()),
                "{after}"
            );
        };
        kept(&clock, "birth");
        let mut now = 5;
        for _ in 0..50 {
            now += 3_000_000;
            let plan = clock.plan_lot(Nanos(now), 0);
            clock.complete_lot(&plan, plan.ticks);
            kept(&clock, "a lot");
        }
        // A lot ended early by a pause, then nothing played.
        now += 100_000_000;
        let plan = clock.plan_lot(Nanos(now), 0);
        clock.complete_lot(&plan, 2);
        kept(&clock, "a lot ended early");
        clock.re_anchor(Nanos(now));
        kept(&clock, "a new anchor");
        // Time dropped.
        now += 1_000_000_000;
        let plan = clock.plan_lot(Nanos(now), 0);
        assert!(plan.dropped.is_some());
        kept(&clock, "time dropped");
        clock.complete_lot(&plan, plan.ticks);
        kept(&clock, "the lot after");
        let Some(quarter) = SimSpeed::new(0.25) else {
            panic!("0.25 is a speed");
        };
        clock.set_speed(quarter, Nanos(now + 1));
        kept(&clock, "a speed");
        now += 40_000_000;
        let plan = clock.plan_lot(Nanos(now), 0);
        clock.complete_lot(&plan, plan.ticks);
        kept(&clock, "a lot at a quarter speed");
        let _ = clock.reload_rate(Rate::new_const(24_000, 1_001), Nanos(now + 2));
        kept(&clock, "a rate");
        now += 500_000_000;
        let plan = clock.plan_lot(Nanos(now), 0);
        clock.complete_lot(&plan, plan.ticks);
        kept(&clock, "a lot at the new rate");
        clock.set_mode(ClockMode::AsFastAsPossible, Nanos(now + 3));
        kept(&clock, "a mode");
        clock.set_step_mode(StepMode::Variable, Nanos(now + 4));
        kept(&clock, "a step mode");
        clock.set_mode(ClockMode::Realtime, Nanos(now + 5));
        let plan = clock.plan_lot(Nanos(now + 9_000_000), 0);
        kept(&clock, "a variable step planned");
        clock.complete_lot(&plan, 1);
        kept(&clock, "a variable step");
    }
}
