//! The wake of an asleep track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.3, §3.10, `005-scene-immobile-et-latence.md` A13.92 (g) and 94, A63.3,
//! which replaces in 92 (g) the sleep up to the next signal of a source by the sleep up to
//! the deadline): the jump over the steps it slept through, mode by mode of the clock. In every
//! mode, an asleep track plays the step it slept until at the instant it would have been played
//! awake, its anchors kept: its game is the same as if it never slept.
//!
//! | Mode of the clock | An asleep track |
//! |-------------------|-----------------|
//! | `realtime`, fixed step | keeps its real anchor: it plays the last step due at the instant it wakes, at the latest the step it slept until, and that step at the instant it would have been played awake; the steps before it are skipped and counted, never played (no burst) |
//! | `as_fast_as_possible` | plays at once the step it slept until; slept without a deadline, its next step: no step is due at an hour there, so a sleep stops the time of its game |
//! | `external`, fixed step | follows the beats of its source as it sleeps: woken by the beat that reaches the step it slept until, it plays from the last step due at the last beat, at most that step; the steps before it are skipped and counted |
//! | `lockstep` | skips the steps of each turn it does not play, at the image of that turn (`skip_turn`), so that its step stays a function of the image number; it wakes for the turn that holds the step it slept until, and plays that turn whole |
//! | variable step | sleeps until the next image of the phase master, where an awake track plays its next step: the duration of that step covers the real time slept, as it would awake; nothing is skipped |
//!
//! The steps skipped are computed by the clock of the track, never walked through: a wake costs
//! a few integer operations, however long the sleep.

use t3dd_base::{Nanos, TickIndex};

use crate::clock::{ClockMode, LotPlan, StepMode, TrackClock};
use crate::track::{SimTrack, TrackState};

/// What tells an asleep track that its sleep is over, by the mode of its clock.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum SleepClock {
    /// `realtime` at a fixed step: the real instant of the step it sleeps until.
    RealTime,
    /// `as_fast_as_possible`: at once, the steps between jumped.
    AtOnce,
    /// `external` at a fixed step: the beat that reaches the step it sleeps until.
    Beats,
    /// `lockstep`: the turns of the images (`skip_turn`).
    Turns,
    /// A variable step: the next image of the phase master.
    Images,
}

/// What tells a track whose clock is `clock`, asleep, that its sleep is over.
#[inline]
pub(crate) fn sleep_clock(clock: &TrackClock) -> SleepClock {
    match (clock.mode(), clock.step_mode()) {
        (ClockMode::AsFastAsPossible, _) => SleepClock::AtOnce,
        (ClockMode::Lockstep, _) => SleepClock::Turns,
        (ClockMode::Realtime | ClockMode::External, StepMode::Variable) => SleepClock::Images,
        (ClockMode::Realtime, StepMode::Fixed) => SleepClock::RealTime,
        (ClockMode::External, StepMode::Fixed) => SleepClock::Beats,
    }
}

/// `track` leaves its sleep at real instant `now`, as the table of the module says, and counts
/// the steps it skipped (`SimTrack::steps_slept`). A track that is not asleep is left as it
/// is. A few integer operations, no allocation.
pub(crate) fn wake_track(track: &mut SimTrack, now: Nanos) {
    leave_sleep(track, now, false);
}

/// `track`, asleep, leaves its sleep at real instant `now` to be paused there, as
/// `wake_track` does but for one step: it stops at the first step not yet due, as an awake
/// track would, which has played the step due already. In real time and under a source, the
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
    let by = sleep_clock(clock);
    // In lockstep the turns jumped the steps as the images came; at a variable step none is
    // skipped: the next step lasts the time slept.
    if matches!(by, SleepClock::Turns | SleepClock::Images) {
        return;
    }
    let from = clock.next_tick();
    let mut to = step_to_wake_at(clock, by, until, now);
    if past_due && until.is_none_or(|until| to < until) && is_due(clock, by, to, now) {
        to = TickIndex(to.0.saturating_add(1));
    }
    skip_to(clock, to);
    track.count_slept(to.0.saturating_sub(from.0));
}

/// Whether the step `tick` of `clock` is due at `now`, woken `by` its clock: in real time, by
/// its instant; under a source, by its last beat. As fast as possible, no step is due at an
/// hour.
#[inline]
fn is_due(clock: &TrackClock, by: SleepClock, tick: TickIndex, now: Nanos) -> bool {
    match by {
        SleepClock::RealTime => clock.due_at(tick) <= now,
        SleepClock::Beats => clock.last_due_external().is_some_and(|last| last >= tick),
        SleepClock::AtOnce | SleepClock::Turns | SleepClock::Images => false,
    }
}

/// The real instant a track asleep until `until` is to wake at, under its `clock`, seen at
/// `now`: at once as fast as possible, where an asleep track jumps to its deadline; when
/// `until` is due in real time, `now` at the earliest. `None` where the wake comes with a beat
/// or an image, which wakes the conductor itself.
#[inline]
pub(crate) fn due_to_wake(clock: &TrackClock, until: TickIndex, now: Nanos) -> Option<Nanos> {
    match sleep_clock(clock) {
        SleepClock::AtOnce => Some(now),
        SleepClock::RealTime => Some(clock.due_at(until).max(now)),
        SleepClock::Beats | SleepClock::Turns | SleepClock::Images => None,
    }
}

/// Whether the source of an asleep track whose clock is `clock` says its sleep, until `until`
/// if a deadline was set, is over: under an external source, a beat reached that step; at a
/// variable step, an image of the phase master left (`image_left`), as an awake track would
/// play its next step; in lockstep, its next turn holds that step, which it plays whole. Read
/// at each cycle for an asleep track in those modes only.
#[inline]
pub(crate) fn source_wakes(clock: &TrackClock, until: Option<TickIndex>, image_left: bool) -> bool {
    match sleep_clock(clock) {
        SleepClock::Beats => {
            until.is_some_and(|until| clock.last_due_external().is_some_and(|last| last >= until))
        }
        SleepClock::Images => image_left,
        SleepClock::Turns => until.is_some_and(|until| in_next_turn(clock, until)),
        SleepClock::RealTime | SleepClock::AtOnce => false,
    }
}

/// Whether an asleep track whose clock is `clock` is woken by the next image of the phase
/// master: at a variable step.
#[inline]
pub(crate) fn wakes_with_images(clock: &TrackClock) -> bool {
    sleep_clock(clock) == SleepClock::Images
}

/// Whether a track whose clock is `clock`, which has just played, falls asleep until `until`
/// in lockstep, or stays awake: it stays awake when its next turn holds that step, which it
/// plays whole. True in the other modes.
#[inline]
pub(crate) fn sleeps_until(clock: &TrackClock, until: TickIndex) -> bool {
    sleep_clock(clock) != SleepClock::Turns || !in_next_turn(clock, until)
}

/// Whether the next turn of `clock` in lockstep, its next steps per image, holds `until`, or
/// passed it.
#[inline]
fn in_next_turn(clock: &TrackClock, until: TickIndex) -> bool {
    until.0
        < clock
            .next_tick()
            .0
            .saturating_add(u64::from(clock.lockstep_substeps()))
}

/// At the image of a turn in lockstep, `track`, asleep in lockstep or woken after the steps of
/// the turn, did not play the turn: the steps of the turn are skipped and counted, its clock at
/// the first step of the next turn. Asleep, it wakes when that turn holds the step it slept
/// until, and says so: it plays that turn whole. Paused since (asleep as the image began to
/// wait), it stays paused at that first step: resumed, it plays the next turn, never the one
/// shown. A few integer operations, no allocation.
pub(crate) fn skip_turn(track: &mut SimTrack) -> bool {
    let until = match track.state {
        TrackState::Asleep { until, .. } => until,
        TrackState::Awake | TrackState::Paused { .. } => None,
    };
    let substeps = u64::from(track.clock.lockstep_substeps());
    let to = TickIndex(track.clock.next_tick().0.saturating_add(substeps));
    skip_to(&mut track.clock, to);
    track.count_slept(substeps);
    if let TrackState::Paused { at } = &mut track.state {
        *at = track.clock.next_tick();
        return false;
    }
    let woke = until.is_some_and(|until| in_next_turn(&track.clock, until));
    if woke {
        track.state = TrackState::Awake;
    }
    woke
}

/// The step an asleep `clock` plays first when it wakes at `now`, woken `by` its clock, asleep
/// until `until` if a deadline was set: as fast as possible, `until`, or the next step without
/// one; in real time, the last step due at `now` under the real anchor kept, at most `until`;
/// under a source, the last step due at its last beat, at most `until`. Never before its next
/// step.
fn step_to_wake_at(
    clock: &TrackClock,
    by: SleepClock,
    until: Option<TickIndex>,
    now: Nanos,
) -> TickIndex {
    let next = clock.next_tick();
    let due = match by {
        SleepClock::AtOnce => return until.unwrap_or(next).max(next),
        SleepClock::Beats => clock.last_due_external(),
        SleepClock::RealTime | SleepClock::Turns | SleepClock::Images => clock.last_due_real(now),
    };
    let due = due.unwrap_or(next);
    until.map_or(due, |until| due.min(until)).max(next)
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
