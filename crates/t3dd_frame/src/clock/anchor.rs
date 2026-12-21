//! The simulated time of a track: the clock and the step its systems read (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! §3.3). Its instants, the anchor of its rate and the exact integer conversions between an
//! instant and a step live in `t3dd_base`, below the world that reads them too.

use t3dd_base::{NS_PER_SECOND, Rate, TickIndex};
pub use t3dd_base::{RateAnchor, SimInstant, tick_at, tick_start};

/// Fixed (math): the factor that turns the quotient rounded down, `⌊a / b⌋`, into the
/// quotient to the nearest, `⌊(2a + b) / 2b⌋`, a half rounded up.
const NEAREST_SCALE: u128 = 2;

/// `above / below` to the nearest, a half rounded up; `below` is never zero, and both are
/// below 2¹²⁶, which every caller's 64-bit products are.
#[inline]
pub(crate) const fn nearest_quotient(above: u128, below: u128) -> u128 {
    (NEAREST_SCALE * above + below) / (NEAREST_SCALE * below)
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
        let seconds_f64 = t3dd_base::seconds_from_nanoseconds(duration_ns);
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
}
