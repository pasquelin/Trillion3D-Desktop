//! The simulated time of a track: its instants, the anchor of its rate, the clock and the
//! step its systems read, and the exact integer conversions between an instant and a step
//! (`docs/design/frame.md` §3.3).

use t3dd_base::{NS_PER_SECOND, Rate, TickIndex};

/// Fixed (math): the factor that turns the quotient rounded down, `⌊a / b⌋`, into the
/// quotient to the nearest, `⌊(2a + b) / 2b⌋`, a half rounded up.
const NEAREST_SCALE: u128 = 2;

/// `above / below` to the nearest, a half rounded up; `below` is never zero, and both are
/// below 2¹²⁶, which every caller's 64-bit products are.
#[inline]
pub(crate) const fn nearest_quotient(above: u128, below: u128) -> u128 {
    (NEAREST_SCALE * above + below) / (NEAREST_SCALE * below)
}

/// An instant of the simulated time of a track, in nanoseconds since its birth. Always
/// computed from a step index and the rate anchor, never summed: it never drifts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct SimInstant(pub u64);

/// Where the instants of a track's steps come from: step `tick` starts at `instant`, and
/// step `k ≥ tick` starts at `instant + ⌊(k − tick) × 10⁹ × den / num⌋` for the rational
/// `rate`. A change of rate, or of step mode, moves the anchor to the first step it governs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RateAnchor {
    /// The first step this anchor governs.
    pub tick: TickIndex,
    /// The instant that step starts at.
    pub instant: SimInstant,
    /// The rate of the steps from that one on.
    pub rate: Rate,
}

impl RateAnchor {
    /// The anchor of a track that is born: step 0 at instant 0.
    pub const fn at_birth(rate: Rate) -> Self {
        Self {
            tick: TickIndex(0),
            instant: SimInstant(0),
            rate,
        }
    }

    /// The anchor that takes over at `tick`, at the rate `rate`: step `tick` keeps the
    /// instant this anchor gives it, and the steps after it follow the new rate. Where a
    /// change of rate takes effect, the first step not played (§3.3).
    #[must_use]
    pub fn moved_to(self, tick: TickIndex, rate: Rate) -> Self {
        Self {
            tick,
            instant: tick_start(self, tick),
            rate,
        }
    }
}

/// The instant step `tick` starts at: `instant₀ + ⌊(tick − tick₀) × 10⁹ × den / num⌋`, in
/// 128-bit integers, exact, computed from the index and never by a sum. A step before the
/// anchor belongs to an earlier anchor, which its caller keeps: it is given the anchor's own
/// instant. An instant past 2⁶⁴ − 1 ns (585 years) stays at that bound.
#[inline]
pub fn tick_start(anchor: RateAnchor, tick: TickIndex) -> SimInstant {
    let since = tick.0.saturating_sub(anchor.tick.0);
    let instant = u128::from(anchor.instant.0) + anchor.rate.instant_ns(since);
    SimInstant(u64::try_from(instant).unwrap_or(u64::MAX))
}

/// The step that contains `at`: the last one that starts at or before it,
/// `tick₀ + rate.index_at_ns(at − instant₀)`, the exact inverse of `tick_start` (`core.md`
/// §3.13): it gives `k` for `tick_start(k)` and for `tick_start(k + 1) − 1 ns`, so no step
/// is lost or doubled, even when a step does not last a whole number of nanoseconds. An
/// instant before the anchor is given the anchor's step.
#[inline]
pub fn tick_at(anchor: RateAnchor, at: SimInstant) -> TickIndex {
    let since = at.0.saturating_sub(anchor.instant.0);
    TickIndex(anchor.tick.0.saturating_add(anchor.rate.index_at_ns(since)))
}

/// The clock of the step being played, a resource of the world: written once per step by
/// the boundary node, before any system. Reading it is depending on the passing of time
/// (§3.10). Real time is never offered to the systems of a simulation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SimClock {
    /// The step.
    pub tick: TickIndex,
    /// The instant it starts at.
    pub start: SimInstant,
    /// The instant whose state it computes: the start of the next step.
    pub end: SimInstant,
}

impl SimClock {
    /// The clock of step `tick` under `anchor`: from its start to the start of the next.
    #[inline]
    pub fn of_tick(anchor: RateAnchor, tick: TickIndex) -> Self {
        Self {
            tick,
            start: tick_start(anchor, tick),
            end: tick_start(anchor, TickIndex(tick.0.saturating_add(1))),
        }
    }
}

/// The duration of a step, the one integrations use: the nominal duration of the rate at a
/// fixed step, computed when the rate changes and constant between two changes; the
/// duration of the step itself at a variable step.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SimStep {
    /// The duration, in nanoseconds: `10⁹ × den / num` rounded to the nearest at a fixed
    /// step (8 333 333 ns at 120 per second; the instants themselves stay exact).
    pub duration_ns: u64,
    /// The duration in seconds, single precision.
    pub seconds: f32,
    /// The duration in seconds, double precision: `den / num` at a fixed step.
    pub seconds_f64: f64,
}

impl SimStep {
    /// The nominal step of `rate`.
    pub fn of_rate(rate: Rate) -> Self {
        let num = u128::from(rate.num());
        let scaled = u128::from(NS_PER_SECOND) * u128::from(rate.den());
        // To the nearest; below 2⁶³, since `scaled` is.
        let duration_ns = u64::try_from(nearest_quotient(scaled, num)).unwrap_or(u64::MAX);
        let seconds_f64 = f64::from(rate.den()) / f64::from(rate.num());
        Self {
            duration_ns,
            // Narrowed to the nearest single-precision value.
            seconds: seconds_f64 as f32,
            seconds_f64,
        }
    }

    /// A step of `duration_ns`: a step of the variable mode.
    pub fn of_duration(duration_ns: u64) -> Self {
        // Exact below 2⁵³ ns (104 days), the nearest value above.
        let seconds_f64 = duration_ns as f64 / NS_PER_SECOND as f64;
        Self {
            duration_ns,
            // Narrowed to the nearest single-precision value.
            seconds: seconds_f64 as f32,
            seconds_f64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_rate_steps_last_their_two_durations() {
        let anchor = RateAnchor::at_birth(Rate::whole(120));
        let mut durations = [0_u64; 2];
        for tick in 0..120 {
            let clock = SimClock::of_tick(anchor, TickIndex(tick));
            let duration = clock.end.0 - clock.start.0;
            assert!(duration == 8_333_333 || duration == 8_333_334);
            durations[usize::from(duration == 8_333_334)] += 1;
        }
        assert!(durations.iter().all(|count| *count > 0));
        assert_eq!(
            tick_start(anchor, TickIndex(120)),
            SimInstant(NS_PER_SECOND)
        );
    }

    #[test]
    fn nominal_step_rounds_to_the_nearest() {
        assert_eq!(SimStep::of_rate(Rate::whole(120)).duration_ns, 8_333_333);
        assert_eq!(SimStep::of_rate(Rate::whole(60)).duration_ns, 16_666_667);
        assert_eq!(
            SimStep::of_rate(Rate::new_const(24_000, 1_001)).duration_ns,
            41_708_333
        );
        let step = SimStep::of_rate(Rate::whole(4));
        assert_eq!(step.duration_ns, 250_000_000);
        assert!((step.seconds_f64 - 0.25).abs() < f64::EPSILON);
    }

    #[test]
    fn moved_anchor_keeps_the_instant_of_its_step() {
        let first = RateAnchor::at_birth(Rate::whole(60));
        let moved = first.moved_to(TickIndex(90), Rate::whole(120));
        assert_eq!(moved.instant, SimInstant(1_500_000_000));
        assert_eq!(tick_start(moved, TickIndex(210)), SimInstant(2_500_000_000));
        assert_eq!(tick_at(moved, SimInstant(1_500_000_000)), TickIndex(90));
        // Before the anchor: its own step and instant.
        assert_eq!(tick_start(moved, TickIndex(3)), moved.instant);
        assert_eq!(tick_at(moved, SimInstant(0)), TickIndex(90));
    }
}
