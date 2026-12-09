//! The timer of fallback (`docs/design/presentation.md` §3.12, line `[clock]`): a refresh at each
//! period of the display read, counted from the first; a refresh missed is skipped, never caught
//! up in a burst. Read by the stage of the output on the thread of the conductor, which sleeps
//! until the next refresh (`OutputStage::next_due`): no thread of its own, no wake at rest.

use t3dd_base::{NanoDuration, Nanos};

/// The timer of one output.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TimerSource {
    period: NanoDuration,
    next: Option<Nanos>,
}

impl TimerSource {
    /// A timer at `period`, its first refresh at the first look.
    pub const fn new(period: NanoDuration) -> Self {
        Self { period, next: None }
    }

    /// Its period.
    pub const fn period(&self) -> NanoDuration {
        self.period
    }

    /// Sets its period: the next refresh keeps its time.
    pub fn set_period(&mut self, period: NanoDuration) {
        self.period = period;
    }

    /// The next refresh; at `now` before the first look.
    pub fn next(&self, now: Nanos) -> Nanos {
        self.next.unwrap_or(now)
    }

    /// Whether a refresh is due at `now`: then the next one is the first after `now` on the grid
    /// of the period, the refreshes missed skipped. Two reads, a few adds.
    pub fn take_due(&mut self, now: Nanos) -> bool {
        let next = self.next.unwrap_or(now);
        if now.0 < next.0 {
            return false;
        }
        let period = self.period.0.max(1);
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
        let mut timer = TimerSource::new(NanoDuration(10));
        assert!(timer.take_due(Nanos(100)));
        assert!(!timer.take_due(Nanos(105)));
        assert!(timer.take_due(Nanos(155)));
        assert_eq!(timer.next(Nanos(0)), Nanos(160));
        assert!(!timer.take_due(Nanos(159)));
    }
}
