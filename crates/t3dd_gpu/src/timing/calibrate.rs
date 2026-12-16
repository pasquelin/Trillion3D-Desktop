//! The clock of the card brought to the monotonic clock of the engine (`docs/design/gpu.md`
//! §3.21, F24 of the annex of §10).
//!
//! **A sample.** The realization reads the clock of the card between two readings of the
//! monotonic clock (`ClockSample`): the true instant of the card's reading lies between them, and
//! their gap is the deviation of the sample, which every API either gives (the largest deviation
//! of a calibrated reading under Vulkan) or lets the caller bound so.
//!
//! **The map.** A tick is brought to nanoseconds by the line through the last calibration, its
//! slope the period measured between the last two calibrations (the middle of each sample), not
//! the nominal period the API states: the two clocks drift, and a measured slope follows the
//! drift where a nominal one lets the error grow with the time since the last calibration. The
//! slope is kept in fixed point, nanoseconds per tick in 32.32, and a conversion is one
//! multiplication of 128 bits: no floating point, the same result on every machine. The first
//! calibration, without a previous one, and a clock of the card that did not move forward (a
//! clock that restarts with the power state of the card) take the nominal period.
//!
//! Everything here runs at the service point of the module, off the image: no allocation, no
//! wait.

use t3dd_base::{NS_PER_SECOND, Nanos};

/// Fixed (format): the bits of the fraction of a period in fixed point, 32.32.
const FRACTION_BITS: u32 = 32;

/// Fixed (format): the scale of the fraction of a period in fixed point, 2^32.
const FRACTION_SCALE: f64 = 4_294_967_296.0;

/// Fixed (format): parts per million in a whole.
const PPM_PER_UNIT: u64 = 1_000_000;

/// The period of a tick of the clock of the card, in nanoseconds, in fixed point 32.32.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TickPeriod(u64);

impl TickPeriod {
    /// The period of a clock of `hz` ticks a second (Direct3D 12 states its clock so); `None`
    /// for a frequency of zero, or a period past what 32 bits of nanoseconds hold.
    pub fn of_frequency(hz: u64) -> Option<Self> {
        if hz == 0 {
            return None;
        }
        let period = (u128::from(NS_PER_SECOND) << FRACTION_BITS) / u128::from(hz);
        u64::try_from(period)
            .ok()
            .filter(|period| *period > 0)
            .map(Self)
    }

    /// The period of a clock whose tick lasts `nanos` nanoseconds (Vulkan and Metal state their
    /// clock so); `None` for a period that is not finite, not above zero, or past what 32 bits
    /// of nanoseconds hold.
    pub fn of_nanos(nanos: f64) -> Option<Self> {
        let fixed = nanos * FRACTION_SCALE;
        // Within the range of a u64 here (a NaN is outside every range): the cast keeps its
        // whole part.
        (1.0..FRACTION_SCALE * FRACTION_SCALE)
            .contains(&fixed)
            .then_some(Self(fixed as u64))
    }

    /// The period of `fixed` nanoseconds per tick in fixed point 32.32.
    pub const fn of_fixed(fixed: u64) -> Self {
        Self(fixed)
    }

    /// The period in fixed point 32.32, nanoseconds per tick.
    pub const fn fixed(self) -> u64 {
        self.0
    }

    /// The period in nanoseconds, as a real number.
    pub fn nanos(self) -> f64 {
        // A period in fixed point: its value at the precision of a double.
        self.0 as f64 / FRACTION_SCALE
    }
}

/// One reading of the clock of the card between two readings of the monotonic clock of the
/// engine (F24, `calibrate_clocks`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClockSample {
    /// The clock of the card, in its ticks.
    pub gpu_ticks: u64,
    /// The monotonic clock of the engine, read just before the clock of the card.
    pub before: Nanos,
    /// The monotonic clock of the engine, read just after the clock of the card.
    pub after: Nanos,
    /// The period of a tick, as the API states it.
    pub period: TickPeriod,
}

impl ClockSample {
    /// The gap between the two readings of the monotonic clock: the most the instant of the
    /// card's reading can be off from either reading.
    pub const fn deviation_ns(&self) -> u64 {
        self.after.0.saturating_sub(self.before.0)
    }

    /// The middle of the two readings of the monotonic clock: the instant taken for the card's
    /// reading.
    pub const fn middle(&self) -> u64 {
        // Half the deviation: a shift by one.
        self.before.0 + (self.deviation_ns() >> 1)
    }
}

/// The map from the ticks of the card to the monotonic clock of the engine: the line through
/// the last calibration, its slope the period measured since the one before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Calibration {
    /// The ticks of the card at the last calibration.
    anchor_ticks: u64,
    /// The monotonic instant of those ticks, in nanoseconds.
    anchor_ns: u64,
    /// The slope, nanoseconds per tick in fixed point 32.32: measured, or the nominal period.
    period: u64,
    /// The nominal period of the last sample.
    nominal: TickPeriod,
    /// The deviation of the last sample.
    deviation_ns: u64,
}

impl Calibration {
    /// The map of a first calibration: the nominal period of `sample`.
    pub(crate) const fn first(sample: &ClockSample) -> Self {
        Self {
            anchor_ticks: sample.gpu_ticks,
            anchor_ns: sample.middle(),
            period: sample.period.fixed(),
            nominal: sample.period,
            deviation_ns: sample.deviation_ns(),
        }
    }

    /// The map after `sample`, the calibration that follows this one: anchored on `sample`,
    /// its slope the period measured from this calibration to it; the nominal period of
    /// `sample` when the clock of the card did not move forward or the monotonic clock did not,
    /// or when the measured period drifts from the nominal one by more than `tolerance_ppm`
    /// parts per million (`gpu.timing.drift_tolerance_ppm`): a measure that far off is wrong,
    /// not a clock. With whether the nominal period was taken back for that drift.
    pub(crate) fn next(&self, sample: &ClockSample, tolerance_ppm: u32) -> (Self, bool) {
        let ticks = sample
            .gpu_ticks
            .checked_sub(self.anchor_ticks)
            .filter(|ticks| *ticks > 0);
        let nanos = sample
            .middle()
            .checked_sub(self.anchor_ns)
            .filter(|nanos| *nanos > 0);
        let measured = ticks.zip(nanos).and_then(|(ticks, nanos)| {
            u64::try_from((u128::from(nanos) << FRACTION_BITS) / u128::from(ticks)).ok()
        });
        let nominal = sample.period.fixed();
        let beyond = measured.is_some_and(|measured| {
            u128::from(measured.abs_diff(nominal)) * u128::from(PPM_PER_UNIT)
                > u128::from(nominal) * u128::from(tolerance_ppm)
        });
        let next = Self {
            anchor_ticks: sample.gpu_ticks,
            anchor_ns: sample.middle(),
            period: measured.filter(|_| !beyond).unwrap_or(nominal),
            nominal: sample.period,
            deviation_ns: sample.deviation_ns(),
        };
        (next, beyond)
    }

    /// The monotonic instant of `ticks` of the card; a tick before the origin of the monotonic
    /// clock is brought to zero, and one past its range to its highest.
    pub(crate) fn nanos_of(&self, ticks: u64) -> Nanos {
        let from = i128::from(ticks) - i128::from(self.anchor_ticks);
        let offset = (from * i128::from(self.period)) >> FRACTION_BITS;
        let at = i128::from(self.anchor_ns) + offset;
        Nanos(u64::try_from(at.max(0)).unwrap_or(u64::MAX))
    }

    /// The drift of the clock of the card from its nominal period, in parts per billion: the
    /// measured slope against the stated one, positive when a tick lasts longer than stated.
    pub(crate) fn drift_ppb(&self) -> i64 {
        let nominal = i128::from(self.nominal.fixed());
        if nominal == 0 {
            return 0;
        }
        let drift = (i128::from(self.period) - nominal) * i128::from(NS_PER_SECOND) / nominal;
        i64::try_from(drift).unwrap_or(if drift < 0 { i64::MIN } else { i64::MAX })
    }

    /// The deviation of the last sample, in nanoseconds.
    pub(crate) const fn deviation_ns(&self) -> u64 {
        self.deviation_ns
    }

    /// The slope, nanoseconds per tick.
    pub(crate) const fn period(&self) -> TickPeriod {
        TickPeriod(self.period)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tolerance of the drift of the tests, the default of the setting.
    const TOLERANCE_PPM: u32 = 1_000;
    /// A tolerance past any drift of the tests.
    const WIDE_PPM: u32 = 2_000_000;

    /// A sample of a clock of the card at `ticks`, read between `before` and `after`, of a
    /// nominal period of `period` nanoseconds.
    fn sample(ticks: u64, before: u64, after: u64, period: f64) -> ClockSample {
        ClockSample {
            gpu_ticks: ticks,
            before: Nanos(before),
            after: Nanos(after),
            period: TickPeriod::of_nanos(period).unwrap_or_else(|| panic!("a period")),
        }
    }

    #[test]
    fn a_period_is_read_from_a_frequency_or_from_nanoseconds() {
        // 1 GHz: one nanosecond a tick, both ways.
        assert_eq!(
            TickPeriod::of_frequency(1_000_000_000),
            TickPeriod::of_nanos(1.0)
        );
        // 24 MHz, a frequency of the clocks of cards: 41.666… ns.
        let period = TickPeriod::of_frequency(24_000_000).map(TickPeriod::nanos);
        assert!(period.is_some_and(|nanos| (nanos - 41.666_666).abs() < 1e-5));
        assert_eq!(TickPeriod::of_frequency(0), None);
        assert_eq!(TickPeriod::of_nanos(0.0), None);
        assert_eq!(TickPeriod::of_nanos(f64::NAN), None);
        assert_eq!(TickPeriod::of_nanos(1e12), None);
    }

    #[test]
    fn the_first_calibration_takes_the_nominal_period() {
        // A clock of 2 ns a tick, read at 1 000 ticks between 10 000 and 10 100 ns.
        let first = Calibration::first(&sample(1_000, 10_000, 10_100, 2.0));
        assert_eq!(first.deviation_ns(), 100);
        assert_eq!(first.nanos_of(1_000), Nanos(10_050));
        assert_eq!(first.nanos_of(1_500), Nanos(11_050));
        assert_eq!(first.nanos_of(900), Nanos(9_850));
        assert_eq!(first.drift_ppb(), 0);
        assert_eq!(Some(first.period()), TickPeriod::of_nanos(2.0));
    }

    #[test]
    fn the_slope_follows_the_drift_between_two_calibrations() {
        // The card states 2 ns a tick; its clock runs 1 000 ppm slow: a tick lasts 2.002 ns.
        let first = Calibration::first(&sample(0, 1_000_000, 1_000_000, 2.0));
        let (later, beyond) = first.next(
            &sample(500_000_000, 1_002_000_000, 1_002_000_000, 2.0),
            TOLERANCE_PPM,
        );
        assert!(!beyond);
        // To a part per billion: the slope is kept to 2^-32 ns.
        assert!(later.drift_ppb().abs_diff(1_000_000) <= 1, "{later:?}");
        // A million ticks after the second calibration: 2 002 000 ns after it, to a nanosecond.
        let after = later.nanos_of(500_000_000 + 1_000_000).0;
        assert!(after.abs_diff(1_002_000_000 + 2_002_000) <= 1);
        // The nominal period would have put the second calibration a millisecond early.
        assert_eq!(first.nanos_of(500_000_000), Nanos(1_001_000_000));
    }

    #[test]
    fn a_drift_past_the_tolerance_takes_the_nominal_period_back() {
        // The card states 1 ns a tick; between two samples it seems to run 2 % slow, far past
        // the tolerance: the measure is wrong, the stated period is taken back.
        let first = Calibration::first(&sample(0, 0, 0, 1.0));
        let (next, beyond) =
            first.next(&sample(1_000_000, 1_020_000, 1_020_000, 1.0), TOLERANCE_PPM);
        assert!(beyond);
        assert_eq!(next.drift_ppb(), 0);
        assert_eq!(next.nanos_of(1_000_100), Nanos(1_020_100));
        // Within the tolerance: kept.
        let (kept, beyond) =
            first.next(&sample(1_000_000, 1_000_500, 1_000_500, 1.0), TOLERANCE_PPM);
        assert!(!beyond);
        assert!(kept.drift_ppb().abs_diff(500_000) <= 1, "{kept:?}");
    }

    #[test]
    fn a_clock_that_did_not_move_forward_takes_the_nominal_period_again() {
        let first = Calibration::first(&sample(1_000, 0, 0, 1.0));
        // A tolerance as wide as the drift: the measure is kept.
        let (measured, _) = first.next(&sample(2_000, 2_000, 2_000, 1.0), WIDE_PPM);
        assert_eq!(measured.drift_ppb(), 1_000_000_000);
        // The card restarted its clock: the period stated is taken back.
        let (restarted, _) = measured.next(&sample(10, 3_000, 3_000, 1.0), WIDE_PPM);
        assert_eq!(restarted.drift_ppb(), 0);
        assert_eq!(restarted.nanos_of(20), Nanos(3_010));
        // Before the origin of the monotonic clock: zero.
        assert_eq!(restarted.nanos_of(0), Nanos(2_990));
        assert_eq!(
            Calibration::first(&sample(5_000, 0, 0, 1.0)).nanos_of(0),
            Nanos(0)
        );
    }
}
