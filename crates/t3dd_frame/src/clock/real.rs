//! When a step is due in real time: the real anchor of a track and the pace of its
//! simulated time (`docs/design/frame.md` §3.3). Only the start time of a step depends on
//! them, never what it computes.

use t3dd_base::{Nanos, TickIndex};

use super::anchor::SimInstant;

/// Fixed (structure): the fixed-point unit of a speed: one is `2³²` units. A speed keeps 32
/// bits after the point (about 2·10⁻¹⁰), so the slowest bound of `frame.time_scale`
/// (`FrameTimeSettings::TIME_SCALE_RANGE`) is kept to well under a millionth of itself.
/// Written once: the precision of a stored number, not a behaviour.
const SPEED_ONE_SHIFT: u32 = 32;

/// One, in units of a speed.
const SPEED_ONE: u64 = 1 << SPEED_ONE_SHIFT;

/// Fixed (structure): the largest count of units a speed holds: past it, the products of
/// `sim_span` and `real_span` could pass 128 bits.
const SPEED_MAX_UNITS: u64 = 1 << 62;

/// The simulated spans `real_span` scales in 64 bits: below it, `sim × 2³²` fits them.
const SPEED_NARROW_SIM: u64 = 1 << (u64::BITS - SPEED_ONE_SHIFT);

/// How fast simulated time runs against real time: the value of `frame.time_scale`. It
/// spaces the steps out or brings them closer; it never changes their size, so it never
/// changes what the simulation computes (DEC-108).
///
/// Kept in fixed point, so that the real instant a step is due at and the steps due at a
/// real instant are exact inverses, in integers: a deadline computed by one is never missed
/// by the other.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SimSpeed {
    units: u64,
}

impl SimSpeed {
    /// Normal speed: one simulated second per real second.
    pub const NORMAL: Self = Self { units: SPEED_ONE };

    /// The speed `scale`, rounded to the nearest unit. `None` unless `scale` is finite,
    /// positive, and between one unit and 2³⁰: `frame.time_scale` is bounded well inside
    /// (`FrameTimeSettings::TIME_SCALE_RANGE`), so a value its registry gives is always taken.
    pub const fn new(scale: f64) -> Option<Self> {
        // Exact powers of two, below 2⁵³.
        let units = (scale * SPEED_ONE as f64).round();
        // A NaN compares false: refused with the rest.
        if !(units >= 1.0 && units <= SPEED_MAX_UNITS as f64) {
            return None;
        }
        Some(Self {
            // A whole number checked within `1 ..= 2⁶²` above: exact.
            units: units as u64,
        })
    }

    /// The speed as a number.
    pub fn as_f64(self) -> f64 {
        // Exact within the bounds of `frame.time_scale`: far fewer units than the 2⁵³ a
        // double holds exactly.
        self.units as f64 / SPEED_ONE as f64
    }

    /// The simulated nanoseconds that pass in `real_ns` real ones: `⌊real × speed⌋`.
    #[inline]
    pub fn sim_span(self, real_ns: u64) -> u64 {
        // Below 2¹²⁶: `real < 2⁶⁴` and `units ≤ 2⁶²`.
        let sim = (u128::from(real_ns) * u128::from(self.units)) >> SPEED_ONE_SHIFT;
        u64::try_from(sim).unwrap_or(u64::MAX)
    }

    /// The fewest real nanoseconds in which `sim_ns` simulated ones pass:
    /// `⌈sim / speed⌉`, the exact inverse of `sim_span` — `sim_span(real_span(s)) ≥ s`,
    /// and `sim_span(real_span(s) − 1) < s`.
    #[inline]
    pub fn real_span(self, sim_ns: u64) -> u64 {
        // At normal speed, `⌈sim × 2³² / 2³²⌉ = sim`: no division.
        if self.units == SPEED_ONE {
            return sim_ns;
        }
        // In 64 bits while `sim × 2³²` fits them; the quotient, at most the dividend, fits too.
        if sim_ns < SPEED_NARROW_SIM {
            return (sim_ns << SPEED_ONE_SHIFT).div_ceil(self.units);
        }
        // Below 2⁹⁶: `sim < 2⁶⁴`.
        let scaled = u128::from(sim_ns) << SPEED_ONE_SHIFT;
        let units = u128::from(self.units);
        u64::try_from(scaled.div_ceil(units)).unwrap_or(u64::MAX)
    }
}

/// When a track's steps are due in real time: step `tick` is due at `real`, and a later
/// step `k` when the simulated time from the start of `tick` to the start of `k` has
/// passed at `speed`. A step is due at the **start** of its interval (§3.3). Re-anchored at
/// each start, resume after a pause, change of speed, of rate or of mode, and when time is
/// dropped, never by a wake where a track sleeps: the next step is then due at once, and no
/// burst follows a pause (CL-7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RealAnchor {
    /// The step due at `real`.
    pub tick: TickIndex,
    /// The simulated instant that step starts at, kept so that no wake of the conductor
    /// computes it again (`frame.md` amendment 5, point 3).
    pub sim: SimInstant,
    /// The real instant that step is due at.
    pub real: Nanos,
    /// The pace of the steps after it.
    pub speed: SimSpeed,
}

impl RealAnchor {
    /// The real instant the simulated instant `sim` is reached at: the anchor's instant plus
    /// the fewest real nanoseconds in which the simulated time from the anchor to `sim`
    /// passes; the anchor's own instant for one before it.
    #[inline]
    pub(crate) fn real_at(self, sim: SimInstant) -> Nanos {
        let span = sim.0.saturating_sub(self.sim.0);
        self.real
            .saturating_add(t3dd_base::NanoDuration(self.speed.real_span(span)))
    }

    /// The simulated instant reached at the real instant `real`, the inverse of `real_at`:
    /// `sim_at(real_at(s)) ≥ s`, and for `s` past the anchor's instant
    /// `sim_at(real_at(s) − 1 ns) < s`; the anchor's own instant before it.
    #[inline]
    pub(crate) fn sim_at(self, real: Nanos) -> SimInstant {
        let elapsed = real.0.saturating_sub(self.real.0);
        SimInstant(self.sim.0.saturating_add(self.speed.sim_span(elapsed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_speed_is_the_identity() {
        let normal = SimSpeed::NORMAL;
        for span in [0, 1, 8_333_333, u64::MAX >> 1] {
            assert_eq!(normal.sim_span(span), span);
            assert_eq!(normal.real_span(span), span);
        }
        assert_eq!(SimSpeed::new(1.0), Some(normal));
    }

    /// `real_span` in 128 bits for every span and speed: what its shorter paths must give.
    fn real_span_wide(units: u64, sim_ns: u64) -> u64 {
        let scaled = u128::from(sim_ns) << SPEED_ONE_SHIFT;
        u64::try_from(scaled.div_ceil(u128::from(units))).unwrap_or(u64::MAX)
    }

    #[test]
    fn real_span_matches_its_wide_form() {
        let spans = [
            0,
            1,
            2,
            8_333_333,
            SPEED_NARROW_SIM - 1,
            SPEED_NARROW_SIM,
            SPEED_NARROW_SIM + 1,
            u64::MAX >> 1,
            u64::MAX - 1,
            u64::MAX,
        ];
        let units = [
            1,
            2,
            3,
            4_294_967,
            SPEED_ONE / 3,
            SPEED_ONE - 1,
            SPEED_ONE,
            SPEED_ONE + 1,
            SPEED_ONE * 64,
            SPEED_MAX_UNITS - 1,
            SPEED_MAX_UNITS,
        ];
        let same = |units: u64, sim: u64| {
            assert_eq!(
                SimSpeed { units }.real_span(sim),
                real_span_wide(units, sim),
                "{units} units, {sim} ns"
            );
        };
        for unit in units {
            for span in spans {
                same(unit, span);
            }
        }
        // A sweep from a fixed seed (splitmix64): spans of every width, speeds of every size.
        let mut state = 0x005E_ED0F_C10C_u64;
        let mut draw = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        for _ in 0..100_000 {
            let span = draw() >> (draw() % 64);
            // At most `2⁶² − 1` units: shifted by 2 to 63 bits.
            let unit = (draw() >> (draw() % 62 + 2)).max(1);
            same(unit, span);
            same(SPEED_ONE, span);
        }
    }

    #[test]
    fn spans_are_exact_inverses() {
        for scale in [0.001, 0.25, 0.3, 1.0 / 3.0, 2.5, 8.0, 64.0] {
            let Some(speed) = SimSpeed::new(scale) else {
                panic!("{scale} is a speed");
            };
            for sim in [
                1_u64,
                7,
                8_333_333,
                8_333_334,
                1_000_000_007,
                86_400_000_000_000,
            ] {
                let real = speed.real_span(sim);
                assert!(speed.sim_span(real) >= sim, "{scale}: {sim}");
                assert!(speed.sim_span(real - 1) < sim, "{scale}: {sim}");
            }
        }
    }

    #[test]
    fn anchor_conversions_are_exact_inverses() {
        for scale in [0.001, 0.25, 1.0 / 3.0, 1.0, 2.5, 64.0] {
            let Some(speed) = SimSpeed::new(scale) else {
                panic!("{scale} is a speed");
            };
            let anchor = RealAnchor {
                tick: TickIndex(12),
                sim: SimInstant(100_000_000),
                real: Nanos(7_000_000_123),
                speed,
            };
            for after in [1_u64, 7, 8_333_333, 1_000_000_007, 86_400_000_000_000] {
                let sim = SimInstant(anchor.sim.0 + after);
                let real = anchor.real_at(sim);
                assert!(anchor.sim_at(real) >= sim, "{scale}: {after}");
                assert!(anchor.sim_at(Nanos(real.0 - 1)) < sim, "{scale}: {after}");
            }
            // Before the anchor, the anchor.
            assert_eq!(anchor.real_at(SimInstant(anchor.sim.0 - 1)), anchor.real);
            assert_eq!(anchor.sim_at(Nanos(anchor.real.0 - 1)), anchor.sim);
            assert_eq!(anchor.real_at(anchor.sim), anchor.real);
            assert_eq!(anchor.sim_at(anchor.real), anchor.sim);
        }
    }

    #[test]
    fn speed_refuses_what_is_not_a_pace() {
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-12, 1e30] {
            assert_eq!(SimSpeed::new(scale), None, "{scale}");
        }
        let Some(quarter) = SimSpeed::new(0.25) else {
            panic!("a quarter is a speed");
        };
        assert!((quarter.as_f64() - 0.25).abs() < f64::EPSILON);
    }
}
