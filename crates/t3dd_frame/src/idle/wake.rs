//! The wake of an asleep track (`docs/design/frame.md` §3.3, §3.10, amendments 8 point 12 and
//! 13 points 92 (g), 94 (a) and 96 (a)): the jump over the steps it slept through, mode by mode
//! of the clock.
//!
//! | Mode of the clock | An asleep track |
//! |-------------------|-----------------|
//! | `realtime`, fixed step | keeps its real anchor: it plays the last step due at the instant it wakes, at the latest the step it slept until, and that step at the instant it would have been played awake; the steps before it are skipped and counted, never played (no burst) |
//! | `as_fast_as_possible`, fixed step | plays at once the step it slept until; slept without a deadline, its next step: no step is due at an hour there, so a sleep stops the time of its game |
//! | `lockstep`, `external`, variable step | the instant of a step is known only when the image, the beat or the step comes: a track does not fall asleep there (`jumps_slept_steps`), and a change of mode wakes it first |
//!
//! The steps skipped are computed by the clock of the track, never walked through: a wake costs
//! a few integer operations, however long the sleep.

use t3dd_base::{Nanos, TickIndex};

use crate::clock::{ClockMode, LotPlan, StepMode, TrackClock};
use crate::track::{SimTrack, TrackState};

/// Whether a track whose clock is `clock` may fall asleep: only in a mode where the jump over
/// the steps it would sleep through is written, so that its game is the same as if it never
/// slept — `realtime` and `as_fast_as_possible`, at a fixed step. In the others, the track
/// stays awake, and the conductor counts the sleeps it held (`frame.status` says why: the
/// mode of the clock).
#[inline]
pub fn jumps_slept_steps(clock: &TrackClock) -> bool {
    clock.step_mode() == StepMode::Fixed
        && matches!(
            clock.mode(),
            ClockMode::Realtime | ClockMode::AsFastAsPossible
        )
}

/// `track` leaves its sleep at real instant `now`, as the table of the module says, and counts
/// the steps it skipped (`SimTrack::steps_slept`). A track that is not asleep is left as it
/// is. Asleep in a mode without the jump — a state set by hand: the conductor never puts a
/// track to sleep there, and wakes it before its mode changes — it takes a new anchor, as after
/// a pause. A few integer operations, no allocation.
pub(crate) fn wake_track(track: &mut SimTrack, now: Nanos) {
    leave_sleep(track, now, false);
}

/// `track`, asleep, leaves its sleep at real instant `now` to be paused there, as
/// `wake_track` does but for one step: it stops at the first step whose instant has not come,
/// as an awake track would, which has played the step due at `now` already. In real time, the
/// step due at `now`, past the steps slept, is skipped too, and counted with them, unless it
/// is the step the track slept until, which is played.
pub(crate) fn wake_to_pause(track: &mut SimTrack, now: Nanos) {
    leave_sleep(track, now, true);
}

/// The way out of a sleep of `wake_track` and of `wake_to_pause` (`past_due`).
fn leave_sleep(track: &mut SimTrack, now: Nanos, past_due: bool) {
    let TrackState::Asleep { until, .. } = track.state else {
        return;
    };
    track.state = TrackState::Awake;
    let clock = &mut track.clock;
    if !jumps_slept_steps(clock) {
        clock.re_anchor(now);
        return;
    }
    let from = clock.next_tick();
    let mut to = step_to_wake_at(clock, until, now);
    if past_due
        && clock.mode() == ClockMode::Realtime
        && until.is_none_or(|until| to < until)
        && clock.due_at(to) <= now
    {
        to = TickIndex(to.0.saturating_add(1));
    }
    skip_to(clock, to);
    track.count_slept(to.0.saturating_sub(from.0));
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

/// The step an asleep `clock` plays first when it wakes at `now`, asleep until `until` if a
/// deadline was set: as fast as possible, `until`, or the next step without one; in real time,
/// the last step due at `now` under the real anchor kept, at most `until`. Never before its
/// next step.
fn step_to_wake_at(clock: &TrackClock, until: Option<TickIndex>, now: Nanos) -> TickIndex {
    let next = clock.next_tick();
    let last = if clock.mode() == ClockMode::AsFastAsPossible {
        until.unwrap_or(next)
    } else {
        let due = clock.last_due_real(now).unwrap_or(next);
        until.map_or(due, |until| due.min(until))
    };
    last.max(next)
}

/// Moves `clock` on to the step `to`, the steps before it proven empty: the clock takes the
/// last of them back as played, so that its next step is `to`, its anchors kept. One call,
/// however many steps are skipped; nothing when `to` is its next step already.
fn skip_to(clock: &mut TrackClock, to: TickIndex) {
    let next = clock.next_tick();
    let Some(last) = to.0.checked_sub(1).filter(|last| *last >= next.0) else {
        return;
    };
    let mut skipped = LotPlan::none(TickIndex(last), clock.anchor(), clock.step());
    skipped.ticks = 1;
    clock.complete_lot(&skipped, skipped.ticks);
}
