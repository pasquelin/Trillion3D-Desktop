//! Catching up and dropping time: how many steps a lot holds, how much lag a track
//! tolerates before it drops time, and the plan of a lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.6).

use t3dd_base::{MS_PER_SECOND, Rate, TickIndex};

use super::anchor::{RateAnchor, SimClock, SimInstant, SimStep, tick_start};
use crate::settings::FrameSimSettings;

/// The bounds of catching up of a track, in steps, as they run: they change only when the
/// ring of frame slots is reloaded (`reload(resource("frame_slots"))`, at the track's
/// service point), so that no slot ever holds more steps than its segment index was
/// reserved for. Until then, a value raised by a setting waits, and the running one holds
/// (test `segment_index_never_grows`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CatchupLimits {
    /// The most steps one lot plays: `frame.sim.max_ticks_per_job`.
    pub max_ticks_per_job: u32,
    /// The most steps due and not begun before the rest is dropped:
    /// `frame.sim.max_backlog_ticks`.
    pub max_backlog_ticks: u32,
    /// The most steps published and not yet taken by the output, and the capacity of the
    /// segment index of each slot: `frame.pipeline.max_pending_ticks`.
    pub max_pending_ticks: u32,
}

impl CatchupLimits {
    /// The limits that follow `max_ticks_per_job`: `backlog_lots` lots of lag tolerated
    /// (`frame.sim.backlog_lots`), as many steps pending — the `auto` rules of
    /// `frame.sim.max_backlog_ticks` and `frame.pipeline.max_pending_ticks`. With
    /// `max_ticks_per_job` itself `auto` (`ticks_per_job_for_span`) and the default span and
    /// lots, about 133 ms of lag at 60, 120 and 240 per second; at most about 133 ms at
    /// another rate, the steps rounded down (83 ms at 24000/1001: one step per lot).
    pub fn derived(max_ticks_per_job: u32, backlog_lots: u32) -> Self {
        let backlog = backlog_for_job(max_ticks_per_job, backlog_lots);
        Self {
            max_ticks_per_job,
            max_backlog_ticks: backlog,
            max_pending_ticks: backlog,
        }
    }
}

/// The `auto` rule of `frame.sim.max_ticks_per_job`: the steps that cover `span_ms` at
/// `rate`, `⌊span_ms × num / (1000 × den)⌋`, within the bounds the setting declares
/// (`FrameSimSettings::MAX_TICKS_PER_JOB_RANGE`) — 4 at 60 per second, 8 at 120, 16 at 240
/// with 67 ms. The same real time is caught up per lot at any rate (DEC-116), up to the upper
/// bound, which the fastest rates reach.
pub fn ticks_per_job_for_span(rate: Rate, span_ms: u32) -> u32 {
    let bounds = FrameSimSettings::MAX_TICKS_PER_JOB_RANGE;
    let steps =
        u64::from(span_ms) * u64::from(rate.num()) / (MS_PER_SECOND * u64::from(rate.den()));
    t3dd_base::saturated_u32_of(steps).clamp(*bounds.start(), *bounds.end())
}

/// The `auto` rule of `frame.sim.max_backlog_ticks`, and through it of
/// `frame.pipeline.max_pending_ticks`: `lots` lots of `job` steps (`frame.sim.backlog_lots`).
fn backlog_for_job(job: u32, lots: u32) -> u32 {
    job.saturating_mul(lots)
}

/// Why time was dropped: the cause `frame.time_dropped` carries.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DropCause {
    /// The simulation fell behind: its steps took longer than real time gave them.
    SimulationLate,
    /// The output took no slot: the published steps reached `max_pending_ticks`, so no
    /// lot could start, and the lag grew.
    OutputLate,
}

/// Time a track dropped at once: the steps due that will never be played, and the time
/// dropped, the lag of the first step not begun (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 5, point 3): in real
/// time, `now − due_at(next)`; driven by an external source, in the source's time, the
/// instant its last beat reached minus the start of that step. The simulation then
/// restarts on time, from the same step: nothing it computes changes, only the time its
/// steps start.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimeDropped {
    /// The steps due that were dropped.
    pub ticks: u64,
    /// The time dropped: the lag of the first step not begun when it was dropped, taken
    /// before the new anchor; in the source's time under an external source.
    pub real_ns: u64,
    /// Why.
    pub cause: DropCause,
}

/// What a track has dropped since it was born.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct DropTotals {
    /// The times it dropped.
    pub events: u64,
    /// The steps dropped.
    pub ticks: u64,
    /// The time dropped, as each drop counts it.
    pub real_ns: u64,
}

impl DropTotals {
    /// Counts `dropped`.
    pub(crate) fn add(&mut self, dropped: TimeDropped) {
        self.events = self.events.saturating_add(1);
        self.ticks = self.ticks.saturating_add(dropped.ticks);
        self.real_ns = self.real_ns.saturating_add(dropped.real_ns);
    }
}

/// The steps of one lot of a track, decided by its clock: a plain value, moved into the
/// lot with the world, from which each step's clock is computed on the worker without
/// asking the conductor. A lot of zero steps plays nothing but its boundary.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LotPlan {
    /// The first step of the lot.
    pub first: TickIndex,
    /// How many steps it plays.
    pub ticks: u32,
    /// The anchor the instants of its steps come from.
    pub anchor: RateAnchor,
    /// The step the systems integrate by.
    pub step: SimStep,
    /// At a variable step: the duration of the lot's single step.
    pub variable_ns: Option<u64>,
    /// Time dropped before this lot, if any.
    pub dropped: Option<TimeDropped>,
}

impl LotPlan {
    /// A lot of no step, from `first`.
    pub(crate) fn none(first: TickIndex, anchor: RateAnchor, step: SimStep) -> Self {
        Self {
            first,
            ticks: 0,
            anchor,
            step,
            variable_ns: None,
            dropped: None,
        }
    }

    /// The clock of the `index`-th step of the lot, from zero.
    #[inline]
    pub fn clock(&self, index: u32) -> SimClock {
        let tick = TickIndex(self.first.0.saturating_add(u64::from(index)));
        match self.variable_ns {
            Some(duration) => {
                let start = tick_start(self.anchor, tick);
                SimClock {
                    tick,
                    start,
                    end: SimInstant(start.0.saturating_add(duration)),
                }
            }
            None => SimClock::of_tick(self.anchor, tick),
        }
    }

    /// The clock of the step after `previous`, a step of this lot: it starts where
    /// `previous` ended, so only its end is computed, one division per step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
    /// amendment 5, point 3). What node 1 writes at each step of a lot after the first.
    #[inline]
    pub fn clock_after(&self, previous: SimClock) -> SimClock {
        let tick = TickIndex(previous.tick.0.saturating_add(1));
        let end = match self.variable_ns {
            Some(duration) => SimInstant(previous.end.0.saturating_add(duration)),
            None => tick_start(self.anchor, TickIndex(tick.0.saturating_add(1))),
        };
        SimClock {
            tick,
            start: previous.end,
            end,
        }
    }

    /// The step after the last of the lot.
    pub fn end(&self) -> TickIndex {
        TickIndex(self.first.0.saturating_add(u64::from(self.ticks)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_job_covers_the_same_span_at_any_rate() {
        assert_eq!(ticks_per_job_for_span(Rate::whole(60), 67), 4);
        assert_eq!(ticks_per_job_for_span(Rate::whole(120), 67), 8);
        assert_eq!(ticks_per_job_for_span(Rate::whole(240), 67), 16);
        assert_eq!(
            ticks_per_job_for_span(Rate::new_const(24_000, 1_001), 67),
            1
        );
        assert_eq!(ticks_per_job_for_span(Rate::whole(1), 1), 1);
        let limits = CatchupLimits::derived(
            ticks_per_job_for_span(Rate::whole(120), 67),
            FrameSimSettings::BACKLOG_LOTS_DEFAULT,
        );
        let backlog = 8 * FrameSimSettings::BACKLOG_LOTS_DEFAULT;
        assert_eq!(limits.max_backlog_ticks, backlog);
        assert_eq!(limits.max_pending_ticks, backlog);
    }

    /// The rule `auto` of `frame.sim.max_ticks_per_job` keeps within the bounds of the
    /// setting: 67 steps at 1 000 per second with a span of 67 ms, brought to the upper bound
    /// (amendment 11 point 39); under the bound, the rule is left as it is.
    #[test]
    fn ticks_per_job_capped_at_1000_hz() {
        // The span of the case the design names, which the rule takes past the bound.
        const SPAN_MS: u32 = 67;
        let most = *FrameSimSettings::MAX_TICKS_PER_JOB_RANGE.end();
        assert_eq!(ticks_per_job_for_span(Rate::whole(1_000), SPAN_MS), most);
        assert_eq!(ticks_per_job_for_span(Rate::whole(120), SPAN_MS), 8);
    }

    /// The lag tolerated is `frame.sim.backlog_lots` lots: three lots of 8 steps are 24.
    #[test]
    fn backlog_follows_its_lots() {
        let limits = CatchupLimits::derived(8, 3);
        assert_eq!(limits.max_backlog_ticks, 24);
        assert_eq!(limits.max_pending_ticks, 24);
    }

    #[test]
    fn clock_after_follows_the_lot() {
        for rate in [Rate::whole(120), Rate::new_const(24_000, 1_001)] {
            let anchor = RateAnchor::at_birth(rate).moved_to(TickIndex(7), rate);
            let mut plan = LotPlan::none(TickIndex(10), anchor, SimStep::of_rate(rate));
            plan.ticks = 1_000;
            let mut clock = plan.clock(0);
            for index in 1..plan.ticks {
                clock = plan.clock_after(clock);
                assert_eq!(clock, plan.clock(index));
            }
        }
    }
}
