//! The wake of an asleep track (`docs/design/frame.md` §3.3, §3.10, amendments 8 point 12 and
//! 13 point 92 (g)): the jump over the steps it slept through, mode by mode of the clock.
//!
//! | Mode of the clock | An asleep track until the step `d` |
//! |-------------------|------------------------------------|
//! | `realtime`, fixed step | plays `d` at the instant it would have been played awake: the real anchor is kept; woken sooner (its mailbox), it plays the last step due then |
//! | `as_fast_as_possible`, fixed step | plays `d` at once: every step is due at once |
//! | `lockstep`, `external`, variable step | the instant of a step is known only when the image, the beat or the step comes; the jump there is not written: the track takes a new anchor at its wake, as after a sleep without a deadline |
//!
//! A sleep without a deadline takes a new anchor at its wake in every mode: its next step is
//! due at once, without a burst (§3.3, CL-7). The steps skipped are computed by the clock of
//! the track, never walked through: a wake costs a few integer operations, however long the
//! sleep.

use t3dd_base::{Nanos, TickIndex};

use crate::clock::{ClockMode, LotPlan, SimInstant, StepMode, TrackClock, tick_at};
use crate::track::{SimTrack, TrackState};

/// `track` leaves its sleep at real instant `now`, as the table of the module says, and gives
/// the steps it skipped. Asleep until a step `d` on a fixed step, in real time or as fast as
/// possible: the steps it slept through were proven empty, so skipping them is playing them;
/// the simulated time moves on as if they were played. Otherwise a new anchor, no step
/// skipped. A track that is not asleep is resumed as before. A few integer operations, no
/// allocation.
pub(crate) fn wake_track(track: &mut SimTrack, now: Nanos) -> u64 {
    let skips = track.clock.step_mode() == StepMode::Fixed
        && matches!(
            track.clock.mode(),
            ClockMode::Realtime | ClockMode::AsFastAsPossible
        );
    match track.state {
        TrackState::Asleep {
            until: Some(until), ..
        } if skips => {
            let from = track.clock.next_tick();
            let to = step_to_wake_at(&track.clock, Some(until), now);
            skip_to(&mut track.clock, to);
            track.state = TrackState::Awake;
            to.0.saturating_sub(from.0)
        }
        _ => {
            track.resume(now);
            0
        }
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

/// The step an asleep `clock` plays first when it wakes at `now`, asleep until `until` if a
/// deadline was set: as fast as possible, `until`, or the next step without one; in real time,
/// the last step due at `now` under the real anchor kept, at most `until`. Never before its
/// next step.
fn step_to_wake_at(clock: &TrackClock, until: Option<TickIndex>, now: Nanos) -> TickIndex {
    let next = clock.next_tick();
    let last = if clock.mode() == ClockMode::AsFastAsPossible {
        until.unwrap_or(next)
    } else {
        let due = last_due_at(clock, now).unwrap_or(next);
        until.map_or(due, |until| due.min(until))
    };
    last.max(next)
}

/// The last step due at real instant `now` under the real anchor of `clock`, if `now` is past
/// it: the step that contains the simulated instant reached at `now`, by the exact inverse of
/// the instant of a step (`tick_at`), as the clock plans its lots in real time. One division,
/// in 128 bits: no overflow however long the sleep.
#[inline]
fn last_due_at(clock: &TrackClock, now: Nanos) -> Option<TickIndex> {
    let real = clock.real_anchor();
    let elapsed = now.0.checked_sub(real.real.0)?;
    let reached = real.sim.0.saturating_add(real.speed.sim_span(elapsed));
    Some(tick_at(clock.anchor(), SimInstant(reached)))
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
