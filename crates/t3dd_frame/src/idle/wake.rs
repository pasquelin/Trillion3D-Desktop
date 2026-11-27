//! The wake of an asleep track (`docs/design/frame.md` §3.3, §3.10, amendment 8 point 12):
//! the jump over the steps it slept through.

use t3dd_base::{Nanos, TickIndex};

use crate::clock::{ClockMode, LotPlan, StepMode, TrackClock};
use crate::track::{SimTrack, TrackState};

/// `track` leaves its sleep at real instant `now`. Asleep until a step `d`, on a fixed step
/// in real time or as fast as possible: the steps it slept through were proven empty, so
/// skipping them is playing them. Its next step is `d` once `d` is due (at once as fast as
/// possible), or, woken sooner, the last step due at `now`; the simulated time moves on as
/// if they were played, and the real anchor is kept, so `d` stays due at its instant. Any
/// other sleep — without a deadline, frame by frame, driven from outside, on a variable
/// step — takes a new anchor: its next step is due now, without a burst (CL-7). A track
/// that is not asleep is resumed as before. A few integer operations, no allocation.
pub(crate) fn wake_track(track: &mut SimTrack, now: Nanos) {
    let skips = track.clock.step_mode() == StepMode::Fixed
        && matches!(
            track.clock.mode(),
            ClockMode::Realtime | ClockMode::AsFastAsPossible
        );
    match track.state {
        TrackState::Asleep {
            until: Some(until), ..
        } if skips => {
            let to = step_to_wake_at(&track.clock, until, now);
            skip_to(&mut track.clock, to);
            track.state = TrackState::Awake;
        }
        _ => track.resume(now),
    }
}

/// The real instant a track asleep until `until` is to wake at, under its `clock`, seen at
/// `now`: at once as fast as possible, where an asleep track jumps to its deadline; when
/// `until` is due otherwise, `now` at the earliest.
#[inline]
pub(crate) fn due_to_wake(clock: &TrackClock, until: TickIndex, now: Nanos) -> Nanos {
    if clock.mode() == ClockMode::AsFastAsPossible {
        now
    } else {
        clock.due_at(until).max(now)
    }
}

/// The step an asleep `clock` plays first when it wakes at `now`, asleep until `until`:
/// `until` as fast as possible, or once due in real time; sooner, the last step due at `now`,
/// found among the steps it slept through by halving (`due_at` grows with the step); its
/// next step when none is due yet. Never past `until`, never before its next step.
fn step_to_wake_at(clock: &TrackClock, until: TickIndex, now: Nanos) -> TickIndex {
    let next = clock.next_tick();
    if until <= next || clock.mode() == ClockMode::AsFastAsPossible || clock.due_at(until) <= now {
        return until.max(next);
    }
    if clock.due_at(next) > now {
        return next;
    }
    // `low` is due at `now`, `high` is not.
    let (mut low, mut high) = (next.0, until.0);
    while low.saturating_add(1) < high {
        let middle = low.midpoint(high);
        if clock.due_at(TickIndex(middle)) <= now {
            low = middle;
        } else {
            high = middle;
        }
    }
    TickIndex(low)
}

/// Moves `clock` on to the step `to` as if the steps before it were played: the lot that
/// takes them back plays at most `u32::MAX` steps, so a jump past it takes several. Its
/// real anchor is kept.
fn skip_to(clock: &mut TrackClock, to: TickIndex) {
    while clock.next_tick() < to {
        let next = clock.next_tick();
        let mut skipped = LotPlan::none(next, clock.anchor(), clock.step());
        skipped.ticks = u32::try_from(to.0 - next.0).unwrap_or(u32::MAX);
        clock.complete_lot(&skipped, skipped.ticks);
    }
}
