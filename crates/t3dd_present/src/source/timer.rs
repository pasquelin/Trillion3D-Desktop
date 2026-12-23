//! The timer of fallback (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12, line `[clock]`): a refresh at each
//! period of the display read, counted from the first; a refresh missed is skipped, never caught
//! up in a burst. The period is given at each look (amendment 28): a new one takes the refresh
//! after the next. Read by the stage of the output on the thread of the conductor, which sleeps
//! until the next refresh (`OutputStage::next_due`): no thread of its own, no wake at rest.

use t3dd_base::{NanoDuration, Nanos, Rate};
use t3dd_platform::{DisplayInfo, DisplayKey};

/// The cadence of the display `on`, or of the fastest display read when the window says none; `None`
/// when no display says its cadence.
pub(crate) fn cadence_of(displays: &[DisplayInfo], on: Option<DisplayKey>) -> Option<Rate> {
    on.and_then(|key| displays.iter().find(|display| display.key == key))
        .and_then(|display| display.nominal)
        .or_else(|| {
            displays
                .iter()
                .filter_map(|display| display.nominal)
                .min_by_key(|rate| rate.instant_ns(1))
        })
}

/// The period of `cadence`, or of `fallback` (`present.fallback_refresh_hz`) when no display says
/// one: an output is never left without a timer.
pub(crate) fn period_of(cadence: Option<Rate>, fallback: Rate) -> NanoDuration {
    let rate = cadence.unwrap_or(fallback);
    let period_of = |rate: Rate| u64::try_from(rate.instant_ns(1)).ok().filter(|ns| *ns > 0);
    NanoDuration(
        period_of(rate)
            .or_else(|| period_of(fallback))
            .unwrap_or(u64::MAX),
    )
}

/// The timer of one output; made by `default`, its first refresh at the first look.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TimerSource {
    next: Option<Nanos>,
}

impl TimerSource {
    /// The next refresh; at `now` before the first look.
    pub fn next(&self, now: Nanos) -> Nanos {
        self.next.unwrap_or(now)
    }

    /// Whether a refresh is due at `now`: then the next one is the first after `now` on the grid
    /// of `period`, the refreshes missed skipped. Two reads, a few adds.
    pub fn take_due(&mut self, now: Nanos, period: NanoDuration) -> bool {
        let next = self.next.unwrap_or(now);
        if now.0 < next.0 {
            return false;
        }
        let period = period.0.max(1);
        let missed = (now.0 - next.0) / period;
        let following = next
            .0
            .saturating_add(missed.saturating_add(1).saturating_mul(period));
        self.next = Some(Nanos(following));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refresh missed is skipped, never caught up: after a stall of many periods, one refresh,
    /// then the grid again. Fault seen failing: the next refresh one period after the last,
    /// whatever `now` (a burst of refreshes after a stall).
    #[test]
    fn a_stall_gives_one_refresh_then_the_grid() {
        let period = NanoDuration(10);
        let mut timer = TimerSource::default();
        assert!(timer.take_due(Nanos(100), period));
        assert!(!timer.take_due(Nanos(105), period));
        assert!(timer.take_due(Nanos(155), period));
        assert_eq!(timer.next(Nanos(0)), Nanos(160));
        assert!(!timer.take_due(Nanos(159), period));
    }

    /// A period changed while the timer runs is taken from the refresh after the next one: the
    /// grid already posed is kept once, then the new period counts. Fault seen failing: the period
    /// fixed when the timer is made (a new `present.fallback_refresh_hz` never taken by a stage
    /// that runs).
    #[test]
    fn a_new_period_is_taken_at_the_next_refresh() {
        let mut timer = TimerSource::default();
        assert!(timer.take_due(Nanos(0), NanoDuration(10)));
        assert_eq!(timer.next(Nanos(0)), Nanos(10));
        assert!(timer.take_due(Nanos(10), NanoDuration(40)));
        assert_eq!(timer.next(Nanos(0)), Nanos(50), "the new period");
    }
}
