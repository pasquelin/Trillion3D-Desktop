//! The simulated time of a track, below every crate that reads it: its instants, the anchor of
//! its rate, and the exact integer conversions between an instant and a step
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.3, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md` §3.6). Written once: the frame loop
//! keeps the anchor, the world compares a deadline with it, and both read these.

use crate::rate::Rate;
use crate::time::TickIndex;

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
    /// change of rate takes effect, the first step not played.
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
/// `tick₀ + rate.index_at_ns(at − instant₀)`, the exact inverse of `tick_start`: it gives `k`
/// for `tick_start(k)` and for `tick_start(k + 1) − 1 ns`, so no step is lost or doubled, even
/// when a step does not last a whole number of nanoseconds. An instant before the anchor is
/// given the anchor's step.
#[inline]
pub fn tick_at(anchor: RateAnchor, at: SimInstant) -> TickIndex {
    let since = at.0.saturating_sub(anchor.instant.0);
    TickIndex(anchor.tick.0.saturating_add(anchor.rate.index_at_ns(since)))
}

/// The first step that starts at or after `at`: the step after the last one that starts
/// strictly before it, the anchor's own step for an instant at or before the anchor's. In
/// integers, exact.
#[inline]
pub fn first_tick_from(anchor: RateAnchor, at: SimInstant) -> TickIndex {
    if at.0 > anchor.instant.0 {
        TickIndex(tick_at(anchor, SimInstant(at.0 - 1)).0.saturating_add(1))
    } else {
        anchor.tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::NS_PER_SECOND;

    /// Steps checked from each step of the test.
    const SPAN: u64 = 400;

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

    /// The first step that starts at or after `at`, by a walk of the steps from `tick`: what
    /// `first_tick_from` gives in one division.
    fn walked(anchor: RateAnchor, tick: TickIndex, at: u64) -> TickIndex {
        let mut step = tick.0;
        while tick_start(anchor, TickIndex(step)).0 < at {
            step += 1;
        }
        TickIndex(step)
    }

    #[test]
    fn an_instant_falls_on_the_first_step_that_starts_at_or_after_it() {
        let rates = [
            Rate::whole(60),
            Rate::whole(120),
            Rate::whole(144),
            Rate::new_const(24_000, 1_001),
        ];
        for rate in rates {
            // An anchor moved off zero, so that its own step and instant are read too.
            let anchor = RateAnchor::at_birth(Rate::whole(30)).moved_to(TickIndex(7), rate);
            for tick in [anchor.tick.0, anchor.tick.0 + 1, anchor.tick.0 + 1_000] {
                let tick = TickIndex(tick);
                for n in 1..SPAN {
                    let start = tick_start(anchor, TickIndex(tick.0 + n)).0;
                    // The start of a step: that step.
                    assert_eq!(
                        first_tick_from(anchor, SimInstant(start)),
                        TickIndex(tick.0 + n)
                    );
                    // One nanosecond more or less: the step after, or that one.
                    assert_eq!(
                        first_tick_from(anchor, SimInstant(start + 1)),
                        TickIndex(tick.0 + n + 1)
                    );
                    assert_eq!(
                        first_tick_from(anchor, SimInstant(start - 1)),
                        walked(anchor, tick, start - 1)
                    );
                }
            }
            // At or before the instant of the anchor: its own step.
            assert_eq!(first_tick_from(anchor, anchor.instant), anchor.tick);
            assert_eq!(first_tick_from(anchor, SimInstant(0)), anchor.tick);
        }
        // Half a second at 60, 120 and 144 steps a second: 30, 60 and 72 steps.
        for (hz, steps) in [(60, 30), (120, 60), (144, 72)] {
            let anchor = RateAnchor::at_birth(Rate::whole(hz));
            assert_eq!(
                first_tick_from(anchor, SimInstant(NS_PER_SECOND / 2)),
                TickIndex(steps)
            );
        }
    }
}
