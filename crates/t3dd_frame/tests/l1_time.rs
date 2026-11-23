//! The instants of a track's steps: exact, at a whole or a rational rate, over a day of
//! simulated time, with the exact inverse that finds the step an instant falls in, an
//! anchor moved by a change of rate included (`docs/design/frame.md` §3.3, §12).

use t3dd_base::{Rate, TickIndex};
use t3dd_frame::clock::{RateAnchor, SimClock, SimInstant, SimStep, tick_at, tick_start};

/// Nanoseconds in a second, for the expected values.
const NS_PER_SECOND: u64 = 1_000_000_000;

/// A day of simulated time, in nanoseconds.
const DAY_NS: u64 = 86_400 * NS_PER_SECOND;

/// The instants `floor(k × 10⁹ × den / num)` for `k = 0, 1, 2…`, computed by adding one step
/// at a time to a whole part and a remainder: exact, and independent of the formula under
/// test.
struct ExactInstants {
    whole: u64,
    remainder: u128,
    step: u128,
    num: u128,
}

impl ExactInstants {
    fn new(rate: Rate) -> Self {
        Self {
            whole: 0,
            remainder: 0,
            step: u128::from(NS_PER_SECOND) * u128::from(rate.den()),
            num: u128::from(rate.num()),
        }
    }

    /// The offset of the current step from the first.
    fn current(&self) -> u64 {
        self.whole
    }

    /// Moves to the next step.
    fn advance(&mut self) {
        self.remainder += self.step;
        let carried = u64::try_from(self.remainder / self.num).unwrap_or(u64::MAX);
        self.whole += carried;
        self.remainder %= self.num;
    }
}

/// Checks the steps of `anchor` from its own step until `end_ns` of simulated time from it:
/// each instant equals the exact fraction, and the inverse gives each step back for its
/// first and its last nanosecond. Gives back the step after the last checked.
fn check_steps(anchor: RateAnchor, end_ns: u64) -> TickIndex {
    let mut exact = ExactInstants::new(anchor.rate);
    let mut tick = anchor.tick;
    loop {
        let start = anchor.instant.0 + exact.current();
        assert_eq!(tick_start(anchor, tick), SimInstant(start), "{tick:?}");
        exact.advance();
        let next = anchor.instant.0 + exact.current();
        assert_eq!(
            tick_at(anchor, SimInstant(start)),
            tick,
            "start of {tick:?}"
        );
        assert_eq!(
            tick_at(anchor, SimInstant(next - 1)),
            tick,
            "end of {tick:?}"
        );
        let clock = SimClock::of_tick(anchor, tick);
        assert_eq!(
            (clock.start, clock.end),
            (SimInstant(start), SimInstant(next))
        );
        tick = TickIndex(tick.0 + 1);
        if next - anchor.instant.0 >= end_ns {
            return tick;
        }
    }
}

#[test]
fn rational_rate_never_drifts() {
    let film = Rate::new_const(24_000, 1_001);
    let video = Rate::new_const(30_000, 1_001);
    let fast_video = Rate::new_const(60_000, 1_001);
    let whole = Rate::whole(120);
    for rate in [film, video, fast_video, whole] {
        // A day from birth.
        let anchor = RateAnchor::at_birth(rate);
        let last = check_steps(anchor, DAY_NS);
        // A day at 30000/1001 per second takes 2 589 411 steps, the first starting at or
        // after the day's end: a whole rate of 30 would take 2 592 000, about 108 steps an
        // hour of drift against a video (§3.16, point 1).
        if rate == video {
            assert_eq!(last, TickIndex(2_589_411));
        }
        // The anchor moved to the step reached, at another rate, for another half day: the
        // instants follow the new anchor exactly, and the inverse finds every step.
        let other = if rate == film { fast_video } else { film };
        let moved = anchor.moved_to(last, other);
        assert_eq!(moved.instant, tick_start(anchor, last));
        check_steps(moved, DAY_NS / 2);
    }
    // At a whole rate, the same instants as the whole formula.
    let anchor = RateAnchor::at_birth(whole);
    for tick in 0..(120 * 86_400_u64) {
        assert_eq!(
            tick_start(anchor, TickIndex(tick)),
            SimInstant(tick * NS_PER_SECOND / 120)
        );
    }
}

#[test]
fn anchor_is_exact() {
    // At 120 per second, the default (DEC-116): two durations only, and step 120 at one
    // second exactly; at 60, likewise.
    for (hz, short, long) in [(120, 8_333_333, 8_333_334), (60, 16_666_666, 16_666_667)] {
        let anchor = RateAnchor::at_birth(Rate::whole(hz));
        for tick in 0..u64::from(hz) * 10 {
            let clock = SimClock::of_tick(anchor, TickIndex(tick));
            let duration = clock.end.0 - clock.start.0;
            assert!(duration == short || duration == long, "{hz}: {tick}");
        }
        assert_eq!(
            tick_start(anchor, TickIndex(u64::from(hz))),
            SimInstant(NS_PER_SECOND)
        );
    }
    // The step that holds an instant is the last that starts at or before it: at 120, the
    // instant 8 333 333 ns is in step 1, which the naive form would put in step 0.
    let anchor = RateAnchor::at_birth(Rate::whole(120));
    assert_eq!(tick_at(anchor, SimInstant(8_333_333)), TickIndex(1));
    assert_eq!(tick_at(anchor, SimInstant(8_333_332)), TickIndex(0));
    // The nominal step of a rate.
    let step = SimStep::of_rate(Rate::whole(120));
    assert_eq!(step.duration_ns, 8_333_333);
    assert!((step.seconds_f64 - 1.0 / 120.0).abs() < f64::EPSILON);
}
